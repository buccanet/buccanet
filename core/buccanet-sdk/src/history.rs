//! The history share a member sends after letting someone in (WhatsApp's model).

use buccanet_protocol::envelope::{Author, Envelope, HISTORY_SHARE_MAX_BYTES, HISTORY_SHARE_MAX_MESSAGES, SharedMessage, TEXT_MAX_CHARS};
use buccanet_protocol::media::AttachmentKind;

use crate::events::{ChatMessage, Quote};
use crate::media::AttachmentView;
use crate::room_state::RoomState;

/// What a member joining later reads of a message: its text, with a line for each attachment it
/// held. The bytes of attachments were sealed for the members of their time, so a share can only
/// say what they were.
fn shared_text(message: &ChatMessage) -> String {
    let lines: Vec<String> = message.attachments.iter().map(attachment_line).collect();
    let text = [lines, vec![message.text.clone()]].concat().into_iter().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n");
    if text.chars().count() > TEXT_MAX_CHARS { message.text.clone() } else { text }
}

pub(crate) fn attachment_line(attachment: &AttachmentView) -> String {
    let duration = attachment.duration_ms.map(|ms| format!(" {}:{:02}", ms / 60_000, ms / 1_000 % 60)).unwrap_or_default();
    match attachment.kind {
        AttachmentKind::Image => "📷 Photo".into(),
        AttachmentKind::Video => format!("🎥 Video{duration}"),
        AttachmentKind::Voice => format!("🎤 Voice message{duration}"),
        AttachmentKind::Audio | AttachmentKind::File => format!("📎 {}", attachment.name.as_deref().unwrap_or("File")),
    }
}

/// The latest messages a share may carry, oldest first.
fn shared_messages(room: &RoomState) -> Vec<SharedMessage> {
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
            text: shared_text(message),
            at: message.at.clone(),
            reply_to: message.reply_to.as_ref().map(Quote::reply_to),
        })
        .collect();
    messages.reverse();
    messages
}

/// The room's title and rules with its latest messages that fit the size cap, oldest first; no
/// message when the room's admins turned history sharing off. Only members' own words go: shared
/// messages are not re-shared, and what happened to the room, deleted or unreadable messages and
/// those past their time stay out.
pub fn build_share(room: &RoomState, shared_by: Author) -> Option<Envelope> {
    let mut messages = shared_messages(room);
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

#[cfg(test)]
mod tests {
    use buccanet_protocol::media::AttachmentKind;

    use super::*;
    use crate::media::TransferState;

    #[test]
    fn a_shared_voice_message_says_what_it_was() {
        let voice = AttachmentView {
            id: "a".into(),
            kind: AttachmentKind::Voice,
            mime: "audio/ogg".into(),
            name: None,
            size: 1,
            width: None,
            height: None,
            duration_ms: Some(71_000),
            waveform: Vec::new(),
            state: TransferState::Ready,
            done: 1,
            total: 1,
        };
        let message = ChatMessage { attachments: vec![voice], ..ChatMessage::default() };
        assert_eq!(shared_text(&message), "🎤 Voice message 1:11");
        let captioned = ChatMessage { text: "Listen".into(), ..message.clone() };
        assert_eq!(shared_text(&captioned), "🎤 Voice message 1:11\nListen");
        assert_eq!(
            (message.excerpt(), captioned.excerpt()),
            ("🎤 Voice message 1:11".to_string(), "Listen".to_string()),
            "a quote says what it answers"
        );
    }
}
