//! One time friend names (`buccanet_protocol::handle`): this person's card left on the relay for
//! ten minutes under a name such as `@funnyMonkey`, sealed under a key the name derives, and the
//! first device that claims the name takes the card and adds the person as a contact, exactly as
//! a contact link does.

use buccanet_credentials::context;
use buccanet_protocol::api::codes;
use buccanet_protocol::handle::{self, ClaimHandle, CreateHandle, HandleClaimed, HandleName};
use buccanet_protocol::person::PersonCard;
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::contacts::Contact;
use crate::error::SdkError;
use crate::time::now_secs;

/// Names drawn before giving up when the relay holds each one live already.
const DRAWS: usize = 3;

/// A friend name this device left, kept while it may live so that deleting the device takes it
/// back: the relay's id of the name and when the relay deletes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftHandle {
    #[serde(with = "buccanet_protocol::b64")]
    pub id: Vec<u8>,
    pub expires_at: String,
}

impl LeftHandle {
    /// Whether the relay may still hold the name at `now`, in Unix seconds. A time that does not
    /// read counts as live: taking back a name that expired costs one refusal.
    fn live(&self, now: u64) -> bool {
        chrono::DateTime::parse_from_rfc3339(&self.expires_at).map_or(true, |expiry| expiry.timestamp() > now as i64)
    }
}

/// A friend name this person left on the relay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Handle {
    /// The name to give, such as `@funnyMonkey`.
    pub name: String,
    /// When the relay deletes the card unclaimed, RFC 3339.
    pub expires_at: String,
}

fn today() -> u64 {
    now_secs() / 86_400
}

fn crypto_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::State(format!("crypto: {error}"))
}

impl Client {
    /// Leaves this person's card on the relay under a fresh friend name, for its first claim
    /// within ten minutes. Draws another name when the relay holds the first one live already.
    pub async fn create_handle(&self) -> Result<Handle, SdkError> {
        // The card names the mailbox invitations reach, so a device opens it before handing one out.
        self.ready().await?;
        self.ensure_mailbox().await?;
        let (card, limit) = {
            let inner = self.inner.lock().await;
            let card = serde_json::to_vec(&inner.own_card()?).map_err(|error| SdkError::State(error.to_string()))?;
            (card, inner.relay_keys()?.limits.handle)
        };
        let mut draws = 1;
        loop {
            let name = HandleName::draw().map_err(crypto_error)?;
            let keys = handle::derive(&name);
            let sealed = handle::seal(&keys, &card).map_err(crypto_error)?;
            let presentation = self.present(&context::handle(today()), limit, 1).await?.remove(0);
            match self.relay.create_handle(&CreateHandle { id: keys.id.clone(), sealed, presentation }).await {
                Ok(created) => {
                    self.keep_handle(LeftHandle { id: keys.id, expires_at: created.expires_at.clone() }).await;
                    return Ok(Handle { name: name.to_string(), expires_at: created.expires_at });
                }
                Err(error) if error.relay_code() == Some(codes::HANDLE_TAKEN) && draws < DRAWS => draws += 1,
                Err(error) => return Err(error),
            }
        }
    }

    /// Takes the card left under a friend name, which deletes it on the relay, and adds its
    /// person as a contact once the card checks out.
    pub async fn claim_handle(&self, name: &str) -> Result<Vec<Contact>, SdkError> {
        let name = HandleName::parse(name).ok_or_else(|| SdkError::Invalid("this is not a friend name such as @funnyMonkey".into()))?;
        self.ready().await?;
        let keys = handle::derive(&name);
        let claimed = self.take_handle(&keys.id).await?;
        let damaged = || SdkError::Invalid(format!("the card left under {name} is damaged"));
        let plaintext = handle::open(&keys, &claimed.sealed).map_err(|_| damaged())?;
        let card: PersonCard = serde_json::from_slice(&plaintext).map_err(|_| damaged())?;
        self.add_card(card).await
    }

    /// Claims the card under a friend name's id, which deletes it on the relay.
    async fn take_handle(&self, id: &[u8]) -> Result<HandleClaimed, SdkError> {
        let limit = self.inner.lock().await.relay_keys()?.limits.handle_claim;
        let presentation = self.present(&context::handle_claim(today()), limit, 1).await?.remove(0);
        self.relay.claim_handle(&ClaimHandle { id: id.to_vec(), presentation }).await
    }

    /// Remembers a name just left, and forgets the ones that expired.
    async fn keep_handle(&self, left: LeftHandle) {
        let mut inner = self.inner.lock().await;
        let now = now_secs();
        inner.state.handles.retain(|held| held.live(now));
        inner.state.handles.push(left);
        self.persist(&inner);
    }

    /// Takes back every friend name this device left that may still live, so the relay holds no
    /// card of this person under one. A name claimed or expired meanwhile is gone already.
    pub(crate) async fn take_back_handles(&self) -> Result<(), SdkError> {
        let now = now_secs();
        let live: Vec<LeftHandle> = self.inner.lock().await.state.handles.iter().filter(|held| held.live(now)).cloned().collect();
        for held in live {
            match self.take_handle(&held.id).await {
                Err(error) if error.relay_code() != Some(codes::HANDLE_UNKNOWN) => return Err(error),
                _ => {}
            }
            let mut inner = self.inner.lock().await;
            inner.state.handles.retain(|kept| kept.id != held.id);
            self.persist(&inner);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_left_name_lives_until_its_expiry() {
        let held = LeftHandle { id: vec![1], expires_at: "2026-12-06T10:10:00.000Z".into() };
        let expiry = chrono::DateTime::parse_from_rfc3339(&held.expires_at).unwrap().timestamp() as u64;
        assert!(held.live(expiry - 1));
        assert!(!held.live(expiry));
        assert!(LeftHandle { id: vec![2], expires_at: "soon".into() }.live(expiry), "a time that does not read counts as live");
    }
}
