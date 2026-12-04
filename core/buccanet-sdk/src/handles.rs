//! One time friend names (`buccanet_protocol::handle`): this person's card left on the relay for
//! ten minutes under a name such as `@funnyMonkey`, sealed under a key the name derives, and the
//! first device that claims the name takes the card and adds the person as a contact, exactly as
//! a contact link does.

use buccanet_credentials::context;
use buccanet_protocol::api::codes;
use buccanet_protocol::handle::{self, ClaimHandle, CreateHandle, HandleName};
use buccanet_protocol::person::PersonCard;
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::contacts::Contact;
use crate::error::SdkError;
use crate::time::now_secs;

/// Names drawn before giving up when the relay holds each one live already.
const DRAWS: usize = 3;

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
            match self.relay.create_handle(&CreateHandle { id: keys.id, sealed, presentation }).await {
                Ok(created) => return Ok(Handle { name: name.to_string(), expires_at: created.expires_at }),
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
        let limit = self.inner.lock().await.relay_keys()?.limits.handle_claim;
        let presentation = self.present(&context::handle_claim(today()), limit, 1).await?.remove(0);
        let claimed = self.relay.claim_handle(&ClaimHandle { id: keys.id.clone(), presentation }).await?;
        let damaged = || SdkError::Invalid(format!("the card left under {name} is damaged"));
        let plaintext = handle::open(&keys, &claimed.sealed).map_err(|_| damaged())?;
        let card: PersonCard = serde_json::from_slice(&plaintext).map_err(|_| damaged())?;
        self.add_card(card).await
    }
}
