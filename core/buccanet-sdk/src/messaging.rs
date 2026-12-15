//! Sending: encrypt, post with the epoch's access token and anonymous credential
//! presentations, and on a stale epoch catch up and encrypt again. Texts go through the outbox.

use buccanet_credentials::context;
use buccanet_protocol::access::stale_tag;
use buccanet_protocol::api::{Accepted, DeviceKind, PostMessage, codes};
use buccanet_protocol::envelope::Envelope;

use crate::client::Client;
use crate::error::SdkError;
use crate::secrets::key_shaped;
use crate::time::now_secs;

const SEND_ATTEMPTS: usize = 3;

/// What an agent may not send: a text shaped like a key. People send what they choose.
/// A message needs text unless it carries attachments, whose caption may be empty. Blank text
/// counts as none; text with words goes as written, spaces and line breaks included.
pub(crate) fn check_sendable(kind: DeviceKind, text: &str, attachments: bool) -> Result<(), SdkError> {
    if text.trim().is_empty() && !attachments {
        return Err(SdkError::Invalid("a message needs text".into()));
    }
    match (kind, key_shaped(text)) {
        (DeviceKind::Agent, Some(rule)) => Err(SdkError::SecretShaped(rule.to_string())),
        _ => Ok(()),
    }
}

impl Client {
    /// Sends a message of a type this version does not define, with the text older clients show
    /// in its place, and returns its seq. It exists for tests of how apps show what they cannot
    /// read; a type this version knows is refused.
    #[doc(hidden)]
    pub async fn send_unknown_type(&self, room_id: &str, kind: &str, fallback: &str) -> Result<u64, SdkError> {
        let envelope = Envelope::Unknown { kind: kind.to_string(), fallback: Some(fallback.to_string()) };
        Ok(self.send_envelope(room_id, &envelope).await?.seq)
    }

    pub(crate) async fn send_envelope(&self, room_id: &str, envelope: &Envelope) -> Result<Accepted, SdkError> {
        self.send_envelope_as(room_id, envelope, &uuid::Uuid::new_v4().to_string()).await
    }

    /// Posts an envelope under the id the relay deduplicates on, so a retry of a message the
    /// relay already took answers with its seq.
    pub(crate) async fn send_envelope_as(&self, room_id: &str, envelope: &Envelope, client_message_id: &str) -> Result<Accepted, SdkError> {
        let plaintext = envelope.encode().map_err(|error| SdkError::Invalid(error.to_string()))?;
        let chunk = matches!(envelope, Envelope::Chunk(_));
        let mut attempt = 1;
        loop {
            let body = PostMessage { quiet: !envelope.wakes(), ..self.seal(room_id, &plaintext, client_message_id, chunk).await? };
            match self.relay.post_message(room_id, &body).await {
                Err(error) if error.is_stale_epoch() && attempt < SEND_ATTEMPTS => {
                    attempt += 1;
                    self.sync().await?;
                }
                Err(error) if error.is_credential_expired() && attempt < SEND_ATTEMPTS => {
                    attempt += 1;
                    self.drop_credential().await;
                }
                Err(error) if error.relay_code() == Some(codes::PRESENTATION_REFUSED) && attempt < SEND_ATTEMPTS => {
                    attempt += 1;
                    self.refresh_room(room_id).await?;
                }
                other => return other,
            }
        }
    }

    /// Encrypts a plaintext for the room's current epoch, with the stale tag of the count of
    /// messages this device sealed there and the presentations its size spends: in the room's
    /// media pace for a chunk of an attachment, where the relay keeps one, else its posting pace.
    async fn seal(&self, room_id: &str, plaintext: &[u8], client_message_id: &str, chunk: bool) -> Result<PostMessage, SdkError> {
        let (mls_message, access, tag, (limit, media), bytes_per) = {
            let mut inner = self.inner.lock().await;
            let limits = inner.relay_keys()?.limits;
            let bytes_per = limits.bytes_per_presentation as usize;
            let room = inner.room_mut(room_id)?;
            room.sealed += 1;
            let media = chunk && limits.media > 0 && !room.listed;
            let pace = if media { (limits.media, true) } else { (room.post_limit, false) };
            let (group_id, tag) = (room.group_id.clone(), stale_tag(&room.member_secret, room.epoch, room.sealed));
            let access = room.access();
            let sealed = inner.mls.encrypt(&group_id, plaintext)?;
            self.persist(&inner);
            (sealed, access, tag, pace, bytes_per)
        };
        let minute = now_secs() / 60;
        let count = mls_message.len().div_ceil(bytes_per).max(1);
        let context = if media { context::media(room_id, minute) } else { context::post(room_id, minute) };
        let presentations = self.present(&context, limit, count).await?;
        Ok(PostMessage {
            access,
            client_message_id: client_message_id.to_string(),
            mls_message,
            stale_tag: tag,
            minute,
            presentations,
            quiet: false,
            media,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_cannot_send_a_key_even_split_by_a_zero_width_space() {
        let split = "here ghp_8RtZq2Lk3Vb\u{200B}N9wXyP4mC7dJ1sF6hG0aTuE5o";
        assert!(matches!(check_sendable(DeviceKind::Agent, split, false), Err(SdkError::SecretShaped(rule)) if rule == "github-pat"));
        assert!(check_sendable(DeviceKind::Human, split, false).is_ok());
        assert!(check_sendable(DeviceKind::Agent, "The OCR pass is done.", false).is_ok());
        assert!(check_sendable(DeviceKind::Agent, "", false).is_err());
        assert!(check_sendable(DeviceKind::Human, " \n ", false).is_err(), "blank text is no text");
        assert!(check_sendable(DeviceKind::Human, "", true).is_ok(), "a photo needs no caption");
    }
}
