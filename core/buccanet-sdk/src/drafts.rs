//! What the person started writing in a room and has not sent, with the message it answers:
//! kept with the room, so both come back when the room opens again, after a restart too, and
//! the text shows in the room list.

use crate::client::Client;
use crate::composing::quoted;
use crate::error::SdkError;
use crate::events::ClientEvent;

/// The longest draft kept, as the longest text a message carries.
const DRAFT_MAX_CHARS: usize = buccanet_protocol::envelope::TEXT_MAX_CHARS;

impl Client {
    /// Keeps the room's draft as written, line breaks and spaces included, and the id of the
    /// message it answers. A blank text clears the text, and no id clears the reply. Call it as the person writes,
    /// at a measured pace, and when they pick or drop a message to answer.
    pub async fn set_draft(&self, room_id: &str, text: &str, reply_to: Option<&str>) -> Result<(), SdkError> {
        if text.chars().count() > DRAFT_MAX_CHARS {
            return Err(SdkError::Invalid("a draft holds at most as much as a message".into()));
        }
        let info = {
            let mut inner = self.inner.lock().await;
            let room = inner.room_mut(room_id)?;
            // The reply already kept stays, even once its message is deleted: the room shows it so.
            let kept = room.draft_reply.clone().filter(|quote| Some(quote.id.as_str()) == reply_to);
            let reply = match kept {
                Some(quote) => Some(quote),
                None => reply_to.map(|id| quoted(room, id)).transpose()?,
            };
            let draft = (!text.trim().is_empty()).then(|| text.to_string());
            if (&room.draft, &room.draft_reply) == (&draft, &reply) {
                return Ok(());
            }
            (room.draft, room.draft_reply) = (draft, reply);
            let info = room.info();
            self.persist(&inner);
            info
        };
        self.host.on_event(ClientEvent::RoomUpdated { room: info });
        Ok(())
    }
}
