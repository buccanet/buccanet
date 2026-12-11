//! The history share a member sends after letting someone in (WhatsApp's model).

use buccanet_protocol::envelope::{Author, Envelope, HISTORY_SHARE_MAX_BYTES, HISTORY_SHARE_MAX_MESSAGES, SharedMessage};

use crate::room_state::RoomState;

/// The room's title and rules with its latest messages that fit the size cap, oldest first; no
/// message when the room's admins turned history sharing off. Only members' own words go: shared
/// messages are not re-shared, and what happened to the room, deleted or unreadable messages and
/// those past their time stay out.
pub fn build_share(room: &RoomState, shared_by: Author) -> Option<Envelope> {
    let share = room.details.share_history;
    let mut messages: Vec<SharedMessage> = room
        .visible()
        .filter(|message| {
            share && !message.shared && message.system.is_none() && !message.deleted && !message.unreadable && !message.unsupported
        })
        .rev()
        .take(HISTORY_SHARE_MAX_MESSAGES)
        .map(|message| SharedMessage {
            id: Some(message.id.clone()),
            seq: message.seq,
            sender_device_id: message.sender_device_id.clone(),
            author: Author { name: message.author_name.clone(), kind: message.author_kind },
            text: message.text.clone(),
            at: message.at.clone(),
        })
        .collect();
    messages.reverse();
    let details = &room.details;
    loop {
        // The cap counts the messages: the photo, at most 64 KB, comes on top of it.
        let envelope = Envelope::HistoryShare {
            shared_by: shared_by.clone(),
            title: room.title.clone(),
            rules: room.rules.clone(),
            messages: messages.clone(),
            description: details.description.clone(),
            photo: Vec::new(),
        };
        let size = envelope.encode().map(|bytes| bytes.len()).unwrap_or(usize::MAX);
        if size <= HISTORY_SHARE_MAX_BYTES {
            let worth = !messages.is_empty()
                || room.title.is_some()
                || room.rules.is_some()
                || details.description.is_some()
                || !details.photo.is_empty();
            let Envelope::HistoryShare { shared_by, title, rules, messages, description, .. } = envelope else { return None };
            let envelope = Envelope::HistoryShare { shared_by, title, rules, messages, description, photo: details.photo.clone() };
            return worth.then_some(envelope);
        }
        if messages.is_empty() {
            return None;
        }
        messages.remove(0);
    }
}
