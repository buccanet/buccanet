//! The messages a device keeps of one room, and when the room last had one.

use buccanet_protocol::message::{is_message_id, log_message_id};

use crate::events::{ChatMessage, Quote};
use crate::room_state::RoomState;
use crate::time::now_ms;

/// When a message says it was written, in milliseconds since the epoch, never later than now: a
/// sender's clock set ahead cannot keep its room at the top of the list.
fn written_ms(message: &ChatMessage, now: u64) -> u64 {
    let at = chrono::DateTime::parse_from_rfc3339(&message.at).map_or(0, |at| at.timestamp_millis().max(0) as u64);
    at.min(now)
}

impl RoomState {
    /// What tells the app this device is out of the room, with the texts it never sent there:
    /// the outbox's, then the draft.
    pub fn left_event(&self) -> crate::events::ClientEvent {
        let queued = self.outbox.iter().map(|outgoing| outgoing.message.text.clone());
        let unsent = queued.chain(self.draft.clone()).filter(|text| !text.trim().is_empty()).collect();
        crate::events::ClientEvent::LeftRoom { room_id: self.room_id.clone(), title: self.title.clone(), unsent }
    }

    /// Inserts in seq order, after what holds the same seq, ignoring an id already present. The
    /// newest message moves the room's activity forward.
    pub fn store_message(&mut self, message: ChatMessage) {
        if self.messages.iter().any(|existing| existing.id == message.id) {
            return;
        }
        self.activity_ms = self.activity_ms.max(written_ms(&message, now_ms()));
        let at = self.messages.partition_point(|existing| existing.seq <= message.seq);
        self.messages.insert(at, message);
        self.cool();
    }

    /// The id a received message goes by: the one its sender drew, unless the room already holds
    /// a message by that id or there is none, then its place in the log.
    pub fn free_message_id(&self, drawn: Option<String>, seq: u64) -> String {
        match drawn {
            Some(id) if is_message_id(&id) && !self.messages.iter().any(|message| message.id == id) => id,
            _ => log_message_id(seq),
        }
    }

    /// The newest message for the room list: the last one still in the outbox, else the last one
    /// stored, with how far it got.
    pub fn last_message(&self) -> Option<ChatMessage> {
        if let Some(outgoing) = self.outbox.last() {
            return Some(outgoing.message.clone());
        }
        self.visible().last().map(|message| self.view(message, self.reached()))
    }

    /// True when a message answers one of this person's messages: one the room holds, or for a
    /// private reply, one of another room as the device found it there.
    pub fn answers_own(&self, message: &ChatMessage) -> bool {
        let Some(quote) = message.reply_to.as_ref() else { return false };
        if quote.origin.is_some() {
            return quote.own;
        }
        self.messages.iter().any(|held| held.id == quote.id && held.own)
    }

    /// The live pinned messages, oldest pin first, as the room's header shows them.
    pub fn pinned(&self) -> Vec<Quote> {
        let now = crate::time::now_ms();
        let held = |id: &str| self.messages.iter().find(|message| message.id == id && !message.deleted);
        self.marks
            .live_pins(now)
            .filter_map(|pin| held(&pin.message_id))
            .map(|message| Quote {
                id: message.id.clone(),
                author_name: message.author_name.clone(),
                excerpt: message.excerpt(),
                available: true,
                deleted: false,
                own: message.own,
                origin: None,
            })
            .collect()
    }

    /// When the room last had a message. A room saved before activity was kept reads it from its
    /// newest message.
    pub fn last_activity_ms(&self) -> u64 {
        let newest = self.messages.last().map_or(0, |message| written_ms(message, now_ms()));
        self.activity_ms.max(newest)
    }
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::DeviceKind;

    use super::*;
    use crate::room_state::tests::room;

    fn message(seq: u64, at: &str) -> ChatMessage {
        ChatMessage {
            room_id: "r".into(),
            id: log_message_id(seq),
            seq,
            sender_device_id: "d".into(),
            author_name: "Ada".into(),
            author_kind: DeviceKind::Agent,
            text: format!("m{seq}"),
            at: at.into(),
            own: false,
            shared: false,
            mentions: vec![],
            unreadable: false,
            ..ChatMessage::default()
        }
    }

    #[test]
    fn messages_stay_ordered_and_unique() {
        let mut room = room();
        for seq in [3, 1, 2, 3] {
            room.store_message(message(seq, "2026-11-23T00:00:00Z"));
        }
        room.note(2, crate::system::SystemEvent::PhotoChanged);
        assert_eq!(room.messages.iter().map(|m| m.seq).collect::<Vec<_>>(), vec![1, 2, 2, 3], "what happened at a seq follows its message");
    }

    #[test]
    fn activity_follows_the_newest_message_and_never_passes_now() {
        let mut room = room();
        room.store_message(message(1, "2026-11-23T10:00:00Z"));
        assert_eq!(room.last_activity_ms(), 1_795_428_000_000);
        room.store_message(message(2, "2026-11-23T09:00:00Z"));
        assert_eq!(room.last_activity_ms(), 1_795_428_000_000, "an older clock does not move the room back");
        room.store_message(message(3, "2999-01-01T00:00:00Z"));
        assert!(room.last_activity_ms() <= now_ms(), "a clock set ahead stops at now");
    }
}
