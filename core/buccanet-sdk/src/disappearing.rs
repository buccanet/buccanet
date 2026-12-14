//! Messages that disappear: while a room's admins set a time, each message written there leaves
//! every device that long after the device received it, the person's own after it was written.
//! A device that was off removes them as soon as it reads the room again, and never shows one
//! past its time.

use crate::client::Client;
use crate::events::ClientEvent;
use crate::processing::Action;
use crate::room_state::RoomState;
use crate::time::now_ms;

impl RoomState {
    /// When a message the room receives now disappears, if the room says so.
    pub fn expiry_from(&self, now: u64) -> Option<u64> {
        (self.details.disappearing_secs > 0).then(|| now + u64::from(self.details.disappearing_secs) * 1000)
    }

    /// Takes out the messages past their time; returns their ids and their attachments' ids.
    pub fn drop_expired(&mut self, now: u64) -> (Vec<String>, Vec<String>) {
        let expired = |expires: Option<u64>| expires.is_some_and(|at| at <= now);
        let (gone, kept): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.messages).into_iter().partition(|message| expired(message.expires_at_ms));
        self.messages = kept;
        let attachments = gone.iter().flat_map(|message| message.attachments.iter().map(|attachment| attachment.id.clone())).collect();
        for message in &gone {
            self.marks.forget(&message.id);
        }
        (gone.into_iter().map(|message| message.id).collect(), attachments)
    }
}

impl Client {
    /// Removes the messages past their time in every room, and tells the app which left.
    pub async fn expire_messages(&self) {
        let now = now_ms();
        let (removed, attachments, requoted) = {
            let mut inner = self.inner.lock().await;
            let mut removed = Vec::new();
            let mut attachments = Vec::new();
            for room in inner.state.rooms.values_mut() {
                let (ids, media) = room.drop_expired(now);
                if !ids.is_empty() {
                    removed.push((room.room_id.clone(), ids));
                    attachments.extend(media);
                }
            }
            // The private replies that quote a message past its time lose their jump target.
            let requoted: Vec<ClientEvent> = removed.iter().flat_map(|(room_id, _)| inner.requote_from(room_id)).collect();
            if !removed.is_empty() {
                self.persist(&inner);
            }
            (removed, attachments, requoted)
        };
        for (room_id, ids) in removed {
            self.host.on_event(ClientEvent::MessagesRemoved { room_id, ids });
        }
        requoted.into_iter().for_each(|event| self.host.on_event(event));
        if !attachments.is_empty() {
            self.deliver(crate::processing::Outcome { events: Vec::new(), actions: vec![Action::ForgetMedia { ids: attachments }] }).await;
        }
    }
}
