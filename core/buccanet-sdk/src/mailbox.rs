//! This person's sealed mailbox: opened on the relay the first time the device goes online, named
//! in its card, followed on its stream, and emptied once each letter is handled. Letters carry
//! invitations from other persons (`direct.rs`).

use buccanet_credentials::context;
use buccanet_protocol::b64;
use buccanet_protocol::crypto::{random, sha256};
use buccanet_protocol::letter::{self, Letter, LetterBody};
use buccanet_protocol::mailbox::{CreateMailbox, DeleteLetters, MAILBOX_ID_BYTES, PostLetter, WatchMailbox};
use buccanet_protocol::person::PersonCard;

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::persons::OwnMailbox;
use crate::time::{now_ms, now_secs};

fn crypto_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::State(format!("crypto: {error}"))
}

impl Inner {
    /// What follows this person's mailbox on the stream, once it has one.
    pub(crate) fn mailbox_watch(&self) -> Option<WatchMailbox> {
        let mailbox = self.state.person.as_ref()?.mailbox.as_ref()?;
        Some(WatchMailbox { mailbox_id: mailbox.id.clone(), secret: mailbox.secret.clone() })
    }
}

impl Client {
    /// Opens this person's mailbox on a relay that has them, the first time; the card then names it.
    pub(crate) async fn ensure_mailbox(&self) -> Result<(), SdkError> {
        let limit = {
            let inner = self.inner.lock().await;
            if inner.state.person.as_ref().is_none_or(|person| person.mailbox.is_some()) {
                return Ok(());
            }
            inner.relay_keys()?.limits.mailbox
        };
        let (id, secret) = (random(MAILBOX_ID_BYTES).map_err(crypto_error)?, random(MAILBOX_ID_BYTES).map_err(crypto_error)?);
        let presentation = self.present(&context::mailbox(now_secs() / 86_400), limit, 1).await?.remove(0);
        self.relay.create_mailbox(&CreateMailbox { mailbox_id: id.clone(), secret_hash: sha256(&secret), presentation }).await?;
        let watch = {
            let mut inner = self.inner.lock().await;
            if let Some(person) = inner.state.person.as_mut() {
                person.mailbox = Some(OwnMailbox { id, secret });
                person.version += 1;
            }
            self.persist(&inner);
            inner.mailbox_watch()
        };
        // An open stream follows the new mailbox at once; a stream still opening picks it up.
        match watch {
            Some(watch) => self.follow_mailbox(watch).await,
            None => Ok(()),
        }
    }

    /// Seals `body` to a person and leaves it in that person's mailbox.
    pub(crate) async fn send_letter(&self, to: &PersonCard, body: LetterBody) -> Result<(), SdkError> {
        let mailbox_id = to.about.mailbox_id.clone().ok_or_else(|| SdkError::Invalid(format!("{} has no mailbox yet", to.about.name)))?;
        let (sealed, limit) = {
            let inner = self.inner.lock().await;
            let from = inner.own_card()?;
            let sent_at_ms = now_ms();
            let bytes = Letter::signed_bytes(&mailbox_id, &from.about.person_id, &body, sent_at_ms);
            let signature = inner.mls.sign(&bytes)?;
            let letter = Letter { from, body, sent_at_ms, signer: inner.state.identity.device_id.clone(), signature };
            let sealed = letter::seal(&to.about.invite_key, &mailbox_id, &letter).map_err(|error| SdkError::State(error.to_string()))?;
            (sealed, inner.relay_keys()?.limits.letter)
        };
        let presentation = self.present(&context::letter(&b64::encode(&mailbox_id), now_secs() / 86_400), limit, 1).await?.remove(0);
        self.relay.post_letter(&PostLetter { mailbox_id, sealed, presentation }).await
    }

    /// Opens a letter from the stream; one that does not open or check out is deleted.
    pub(crate) async fn on_letter(&self, mailbox_id: &[u8], letter_id: &str, sealed: &[u8]) {
        let opened = {
            let inner = self.inner.lock().await;
            let Some(person) = inner.state.person.as_ref() else { return };
            letter::open(&person.invite.private, mailbox_id, sealed).ok().filter(|letter| letter.check(mailbox_id).is_ok())
        };
        match opened {
            Some(letter) => self.on_invitation(letter_id, letter).await,
            None => self.delete_letter(letter_id).await,
        }
    }

    /// Reads the letters waiting in the mailbox without a stream, so a device woken by a push
    /// sees its invitations. Relays that wake devices list them (`features::WAKES`), and this
    /// device knows its relay does once it holds the gateway's key.
    pub(crate) async fn check_mailbox(&self) -> Result<(), SdkError> {
        let watch = {
            let inner = self.inner.lock().await;
            inner.state.wakes.key.as_ref().and(inner.mailbox_watch())
        };
        let Some(watch) = watch else { return Ok(()) };
        for letter in self.relay.waiting_letters(&watch).await?.letters {
            self.on_letter(&watch.mailbox_id, &letter.letter_id, &letter.sealed).await;
        }
        Ok(())
    }

    /// Removes a handled letter from the mailbox.
    pub(crate) async fn delete_letter(&self, letter_id: &str) {
        let Some(mailbox) = self.inner.lock().await.mailbox_watch() else { return };
        let body = DeleteLetters { mailbox, letter_ids: vec![letter_id.to_string()] };
        if let Err(error) = self.relay.delete_letters(&body).await {
            tracing::warn!("letter {letter_id}: {error}");
        }
    }
}
