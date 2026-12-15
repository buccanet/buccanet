//! Which messages wake an agent, and the wake an agent reads for each.

use std::collections::BTreeMap;

use buccanet_sdk::{AttachmentView, ChatMessage, DeviceKind, TransferState};
use serde::{Deserialize, Serialize};

use crate::briefing::Note;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wake {
    pub room_id: String,
    pub room_title: Option<String>,
    pub seq: u64,
    pub from: Option<Author>,
    pub text: Option<String>,
    /// The owner's instructions, in full when the agent does not have this version yet.
    #[serde(default)]
    pub instructions: Option<Note>,
    /// The room's rules, in full when the agent does not have this version yet.
    #[serde(default)]
    pub rules: Option<Note>,
    /// The message names this agent with `@`.
    #[serde(default)]
    pub mentions_you: bool,
    /// This agent's device sent the message: an earlier answer, or its owner writing as it.
    #[serde(default)]
    pub from_you: bool,
    /// What the message carries besides its text, such as `image at /path/photo.jpg` or `file
    /// report.pdf (still downloading)`, a poll or an event, so an agent knows a message with no
    /// text is not empty and where to open what it holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carries: Vec<String>,
    /// The attachments of a message that woke the agent earlier landed on this machine: `carries`
    /// says where each file is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub attachments_ready: bool,
}

/// Where each attachment of a message is on this machine, by attachment id: a file the agent can open.
pub type Paths = BTreeMap<String, String>;

/// An attachment in a few words: its kind and name, then where its file is, or why there is none yet.
pub fn attachment_label(attachment: &AttachmentView, path: Option<&str>) -> String {
    let kind = format!("{:?}", attachment.kind).to_lowercase();
    let named = attachment.name.as_ref().map_or(kind.clone(), |name| format!("{kind} {name}"));
    match (path, attachment.state) {
        (Some(path), _) => format!("{named} at {path}"),
        (None, TransferState::Downloading) => format!("{named} (still downloading)"),
        (None, TransferState::Failed) => format!("{named} (could not be downloaded)"),
        (None, TransferState::Ready | TransferState::Uploading) => named,
    }
}

/// What a message carries besides its text, in a few words each.
fn carried(message: &ChatMessage, paths: &Paths) -> Vec<String> {
    let label = |attachment: &AttachmentView| attachment_label(attachment, paths.get(&attachment.id).map(String::as_str));
    let mut carries: Vec<String> = message.attachments.iter().map(label).collect();
    if let Some(poll) = &message.poll {
        carries.push(format!("poll: {}", poll.question));
    }
    if let Some(event) = &message.event {
        carries.push(format!("event: {} at {}", event.info.title, event.info.starts_at));
    }
    carries
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Author {
    pub device_id: String,
    pub name: String,
    pub kind: DeviceKind,
}

/// A readable message from another member, not one shared from earlier history nor a note of
/// what happened to the room.
fn fresh(message: &ChatMessage) -> bool {
    !message.own && !message.shared && !message.unreadable && message.system.is_none()
}

/// Whether a message wakes the agent behind device `me`: a readable one from another member,
/// and when it names members with `@`, only when it names this one. Messages not for it stay
/// readable.
pub fn wakes(message: &ChatMessage, me: &str) -> bool {
    let for_me = message.mentions.is_empty() || message.mentions_all || message.mentions.iter().any(|id| id == me);
    fresh(message) && for_me
}

impl Wake {
    /// The wake of a message from another member that woke the agent behind device `me`, with
    /// the files of the attachments already on this machine.
    pub fn message(message: &ChatMessage, room_title: Option<String>, me: &str, paths: &Paths) -> Self {
        let author = Author { device_id: message.sender_device_id.clone(), name: message.author_name.clone(), kind: message.author_kind };
        Self {
            room_id: message.room_id.clone(),
            room_title,
            seq: message.seq,
            from: Some(author),
            text: Some(message.text.clone()),
            instructions: None,
            rules: None,
            mentions_you: message.mentions_all || message.mentions.iter().any(|id| id == me),
            from_you: message.own,
            carries: carried(message, paths),
            attachments_ready: false,
        }
    }

    /// The wake that says where the attachments of an earlier message are now that they landed:
    /// `message` holds those attachments, and `paths` their files.
    pub fn attachments_ready(message: &ChatMessage, room_title: Option<String>, paths: &Paths) -> Self {
        let label = |attachment: &AttachmentView| attachment_label(attachment, paths.get(&attachment.id).map(String::as_str));
        let carries = message.attachments.iter().map(label).collect();
        let author = Author { device_id: message.sender_device_id.clone(), name: message.author_name.clone(), kind: message.author_kind };
        Self { seq: message.seq, from: Some(author), carries, attachments_ready: true, ..Self::joined(&message.room_id, room_title) }
    }

    pub fn joined(room_id: &str, room_title: Option<String>) -> Self {
        Self {
            room_id: room_id.to_string(),
            room_title,
            seq: 0,
            from: None,
            text: None,
            instructions: None,
            rules: None,
            mentions_you: false,
            from_you: false,
            carries: Vec::new(),
            attachments_ready: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use buccanet_sdk::{AttachmentKind, SystemEvent};

    use super::*;

    #[test]
    fn notes_wake_nobody_and_attachments_are_told() {
        let note = ChatMessage { system: Some(SystemEvent::PhotoChanged), ..message("", &[], false) };
        assert!(!wakes(&note, "me"), "what happened to the room wakes no agent");
        let photo = photo_view();
        let sent = ChatMessage { attachments: vec![photo], mentions_all: true, ..message("", &["bob"], false) };
        let wake = Wake::message(&sent, None, "me", &Paths::new());
        assert!(wakes(&sent, "me") && wake.mentions_you, "naming everyone names this agent");
        assert_eq!(wake.carries, ["image"]);
        let paths = Paths::from([("a".to_string(), "/p/files/a.jpg".to_string())]);
        assert_eq!(Wake::message(&sent, None, "me", &paths).carries, ["image at /p/files/a.jpg"]);
        let pdf = AttachmentView { id: "b".into(), name: Some("report.pdf".into()), state: TransferState::Downloading, ..photo_view() };
        let waiting = ChatMessage { attachments: vec![pdf.clone()], ..message("", &[], false) };
        assert_eq!(Wake::message(&waiting, None, "me", &Paths::new()).carries, ["image report.pdf (still downloading)"]);
        let landed = Paths::from([("b".to_string(), "/p/files/b.pdf".to_string())]);
        let arrived = ChatMessage { attachments: vec![AttachmentView { state: TransferState::Ready, ..pdf }], ..waiting };
        let ready = Wake::attachments_ready(&arrived, None, &landed);
        assert!(ready.attachments_ready && ready.text.is_none());
        assert_eq!(ready.carries, ["image report.pdf at /p/files/b.pdf"]);
    }

    fn photo_view() -> AttachmentView {
        AttachmentView {
            id: "a".into(),
            kind: AttachmentKind::Image,
            mime: "image/jpeg".into(),
            name: None,
            size: 10,
            width: None,
            height: None,
            duration_ms: None,
            waveform: Vec::new(),
            state: TransferState::Ready,
            done: 1,
            total: 1,
        }
    }

    fn message(text: &str, mentions: &[&str], own: bool) -> ChatMessage {
        ChatMessage {
            room_id: "r".into(),
            id: String::new(),
            seq: 1,
            sender_device_id: if own { "me".into() } else { "ada".into() },
            author_name: "Ada".into(),
            author_kind: DeviceKind::Human,
            text: text.into(),
            at: "2026-11-26T10:00:00Z".into(),
            own,
            shared: false,
            mentions: mentions.iter().map(|id| id.to_string()).collect(),
            unreadable: false,
            ..ChatMessage::default()
        }
    }

    #[test]
    fn everyone_rule_wakes_on_messages_for_all_or_for_this_agent() {
        assert!(wakes(&message("hi all", &[], false), "me"));
        assert!(wakes(&message("@Petrel hi", &["me"], false), "me"));
        assert!(!wakes(&message("@Bob hi", &["bob"], false), "me"));
        assert!(!wakes(&message("my own line", &[], true), "me"));
    }
}
