//! Read positions and typing: the person's read position is kept with the room and told to its
//! members, and typing is told while it lasts. Both go as signals to the members online, only
//! when this device shares them, and only in rooms small enough for it to matter.

use buccanet_protocol::signal::SignalBody;

use crate::client::Client;
use crate::error::SdkError;
use crate::events::{ClientEvent, RoomInfo};
use crate::room_state::RoomState;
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
            let tell = tells_read(share, room);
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

    /// Tells a room's members that the person read up to the message they just sent, which moved
    /// their position past what others wrote before it. A failure only delays the receipt to the
    /// next presence signal, so it is logged and the sent message stays sent.
    pub(crate) async fn tell_read_by_sending(&self, room_id: &str, seq: u64) {
        if let Err(error) = self.send_signal(room_id, SignalBody::Read { seq }).await {
            tracing::warn!("read in room {room_id}: {error}");
        }
    }

    /// Tells a room that the person types, or stopped. Call it on each change of the draft: the
    /// room hears it at a measured pace, and stops showing it a few seconds after the last word.
    pub async fn set_typing(&self, room_id: &str, active: bool) -> Result<(), SdkError> {
        self.tell_composing(room_id, active, false).await
    }

    /// Tells a room that the person records a voice message, or stopped; members see it apart
    /// from typing. Call it when recording starts and when it ends.
    pub async fn set_recording(&self, room_id: &str, active: bool) -> Result<(), SdkError> {
        self.tell_composing(room_id, active, true).await
    }

    async fn tell_composing(&self, room_id: &str, active: bool, voice: bool) -> Result<(), SdkError> {
        let small = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            inner.state.privacy.share_typing && !room.listed && room.members.len() <= READING_ROOM_MAX
        };
        // Typing and recording pace apart, so starting to record right after typing tells it.
        let key = if voice { format!("{room_id}#voice") } else { room_id.to_string() };
        let send = small && self.live.lock().expect("the live state lock").typing_to_send(&key, active, now_ms());
        if !send {
            return Ok(());
        }
        let body = if voice { SignalBody::Recording { active } } else { SignalBody::Typing { active } };
        self.send_signal(room_id, body).await
    }
}

/// Whether this device tells a room's members how far the person read: when the person shares it,
/// in rooms that are not listed and small enough for it to matter.
pub(crate) fn tells_read(share_read: bool, room: &RoomState) -> bool {
    share_read && !room.listed && room.members.len() <= READING_ROOM_MAX
}
