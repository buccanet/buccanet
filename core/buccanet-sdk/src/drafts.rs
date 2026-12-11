//! What the person started writing in a room and has not sent: kept with the room, so it comes
//! back when the room opens again, after a restart too, and shows in the room list.

use crate::client::Client;
use crate::error::SdkError;
use crate::events::ClientEvent;

/// The longest draft kept, as the longest text a message carries.
const DRAFT_MAX_CHARS: usize = buccanet_protocol::envelope::TEXT_MAX_CHARS;

impl Client {
    /// Keeps the room's draft as written, line breaks and spaces included; an empty or blank
    /// draft clears it. Call it as the person writes, at a measured pace.
    pub async fn set_draft(&self, room_id: &str, text: &str) -> Result<(), SdkError> {
        if text.chars().count() > DRAFT_MAX_CHARS {
            return Err(SdkError::Invalid("a draft holds at most as much as a message".into()));
        }
        let draft = (!text.trim().is_empty()).then(|| text.to_string());
        let info = {
            let mut inner = self.inner.lock().await;
            let room = inner.room_mut(room_id)?;
            if room.draft == draft {
                return Ok(());
            }
            room.draft = draft;
            let info = room.info();
            self.persist(&inner);
            info
        };
        self.host.on_event(ClientEvent::RoomUpdated { room: info });
        Ok(())
    }
}
