//! Read positions and typing: the person's read position is kept with the room and told to its
//! members, and typing is told while it lasts. Both go as signals to the members online, only
//! when this device shares them, and only in rooms small enough for it to matter.

use buccanet_protocol::signal::SignalBody;

use crate::client::Client;
use crate::error::SdkError;
use crate::events::{ClientEvent, RoomInfo};
use crate::time::now_ms;

/// Typing and read positions go to rooms of at most this many members that are not listed.
const READING_ROOM_MAX: usize = 256;

impl Client {
    /// Records that the person read a room up to `seq`, and tells its members when it is shared.
    pub async fn mark_read(&self, room_id: &str, seq: u64) -> Result<RoomInfo, SdkError> {
        if self.inner.lock().await.room(room_id)?.prefs.marked_unread {
            self.set_marked_unread(room_id, false).await?;
        }
        let (info, tell) = {
            let mut inner = self.inner.lock().await;
            let share = inner.state.privacy.share_read;
            let room = inner.room_mut(room_id)?;
            let seq = seq.min(room.last_seq);
            if seq <= room.read_seq {
                return Ok(room.info());
            }
            room.read_seq = seq;
            let tell = share && !room.listed && room.members.len() <= READING_ROOM_MAX;
            let info = room.info();
            self.persist(&inner);
            (info, tell)
        };
        self.host.on_event(ClientEvent::RoomUpdated { room: info.clone() });
        if tell {
            self.send_signal(room_id, SignalBody::Read { seq: info.read_seq }).await?;
        }
        Ok(info)
    }

    /// Tells a room that the person types, or stopped. Call it on each change of the draft: the
    /// room hears it at a measured pace, and stops showing it a few seconds after the last word.
    pub async fn set_typing(&self, room_id: &str, active: bool) -> Result<(), SdkError> {
        let small = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            inner.state.privacy.share_typing && !room.listed && room.members.len() <= READING_ROOM_MAX
        };
        let send = small && self.live.lock().expect("the live state lock").typing_to_send(room_id, active, now_ms());
        if !send {
            return Ok(());
        }
        self.send_signal(room_id, SignalBody::Typing { active }).await
    }
}
