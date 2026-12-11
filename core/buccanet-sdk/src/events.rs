//! What a host app sees: rooms, messages and the events that change them.

use buccanet_protocol::api::{DeviceKind, RoomPolicy};
use buccanet_protocol::envelope::RoomRules;
pub use buccanet_protocol::message::LinkPreview;
use buccanet_protocol::wake::NotificationLevel;
use serde::{Deserialize, Serialize};

pub use crate::activity::{Activity, Presence};
pub use crate::contacts::Contact;
pub use crate::devices::DeviceInfo;
pub use crate::direct::Invitation;
pub use crate::gatherings::{EventView, PollView};
pub use crate::media::AttachmentView;
pub use crate::organizing::ChatList;
pub use crate::system::SystemEvent;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberInfo {
    pub device_id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub admin: bool,
    /// The person this device belongs to, once its card is known.
    #[serde(default)]
    pub person_id: Option<String>,
    /// The id of the member's photo, the hex SHA-256 of its image: `Client::photo` returns it.
    #[serde(default)]
    pub photo: Option<String>,
    /// The person silenced this member in the room: its messages notify nobody here.
    #[serde(default)]
    pub silenced: bool,
    /// A device of this person: this one or another on its roster.
    #[serde(default)]
    pub own: bool,
    /// The person checked this device by its safety number.
    #[serde(default)]
    pub verified: bool,
}

impl MemberInfo {
    /// A device in the MLS tree that the relay never introduced.
    pub fn unverified(device_id: &str) -> Self {
        let short: String = device_id.chars().take(8).collect();
        Self {
            device_id: device_id.to_string(),
            name: format!("Unverified device {short}"),
            kind: DeviceKind::Agent,
            admin: false,
            person_id: None,
            photo: None,
            silenced: false,
            own: false,
            verified: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomInfo {
    pub room_id: String,
    pub title: Option<String>,
    pub policy: RoomPolicy,
    pub members: Vec<MemberInfo>,
    /// True when this device is an admin of the room.
    pub admin: bool,
    pub last_seq: u64,
    /// What the room admins ask of every member.
    pub rules: Option<RoomRules>,
    /// The room has a public listing: anyone who knows its slug can ask to join, and can read
    /// what is written there once in.
    #[serde(default)]
    pub listed: bool,
    /// The last seq the person read here, and the texts of others after it.
    #[serde(default)]
    pub read_seq: u64,
    #[serde(default)]
    pub unread: u32,
    /// The other person, when the room is a direct chat.
    #[serde(default)]
    pub peer: Option<String>,
    /// The person's own devices room, which apps keep out of the room list.
    #[serde(default)]
    pub devices: bool,
    /// How often the room wakes this device and notifies the person.
    #[serde(default)]
    pub notifications: NotificationLevel,
    /// When the room last had a message, or was created or joined, in milliseconds since the
    /// epoch. `rooms()` lists the most recent first.
    #[serde(default)]
    pub last_activity_ms: u64,
    /// The newest message, for the room list's preview.
    #[serde(default)]
    pub last_message: Option<ChatMessage>,
    /// What the person started writing here and has not sent; the room list shows it in place
    /// of the newest message.
    #[serde(default)]
    pub draft: Option<String>,
    /// The messages pinned for the room's members, oldest pin first.
    #[serde(default)]
    pub pinned: Vec<Quote>,
    /// When the person pinned the room to the top of the list; `rooms()` lists pinned rooms first,
    /// the latest pinned on top.
    #[serde(default)]
    pub pinned_at_ms: Option<u64>,
    /// Out of the main list, in the archive.
    #[serde(default)]
    pub archived: bool,
    /// Marked unread by the person as a reminder; reading the room takes the mark off.
    #[serde(default)]
    pub marked_unread: bool,
    /// Behind the device's own unlock: apps hide its previews and notifications' content.
    #[serde(default)]
    pub locked: bool,
    /// The ids of the person's lists the room belongs to.
    #[serde(default)]
    pub lists: Vec<String>,
    /// What its admins say the room is for.
    #[serde(default)]
    pub description: Option<String>,
    /// The id of the room's photo; `room_photo` returns its image.
    #[serde(default)]
    pub photo: Option<String>,
    /// Only admins write; apps put an explanation in place of the composer when `may_write` is false.
    #[serde(default)]
    pub admins_only: bool,
    /// Seconds after which new messages disappear; 0 keeps them.
    #[serde(default)]
    pub disappearing_secs: u32,
    /// New members receive the latest messages.
    #[serde(default)]
    pub share_history: bool,
    /// This device may write here.
    #[serde(default)]
    pub may_write: bool,
    /// Unread messages that name the person, name everyone or answer it, and the first of them
    /// to jump to.
    #[serde(default)]
    pub unread_mentions: u32,
    #[serde(default)]
    pub first_unread_mention: Option<String>,
}

impl RoomInfo {
    /// The name apps show: the title, or for a direct chat the other person's name.
    pub fn name(&self) -> Option<String> {
        if self.title.is_some() {
            return self.title.clone();
        }
        let peer = self.peer.as_ref()?;
        self.members.iter().find(|member| member.person_id.as_ref() == Some(peer)).map(|member| member.name.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub room_id: String,
    /// Names the message in its room: the id its sender drew, or `seq-<seq>` for a text without
    /// one. Apps key their lists by it, since a message waiting in the outbox has no seq yet.
    #[serde(default)]
    pub id: String,
    /// The message's place in the room's log; 0 while it waits in the outbox.
    pub seq: u64,
    pub sender_device_id: String,
    pub author_name: String,
    pub author_kind: DeviceKind,
    pub text: String,
    pub at: String,
    /// Written by this person, from this device or another device on its roster.
    pub own: bool,
    /// Imported from a history share made by another member.
    pub shared: bool,
    /// The members the text names with `@`, by device id.
    #[serde(default)]
    pub mentions: Vec<String>,
    /// This device could not decrypt the message: `text` says so in place of its content.
    #[serde(default)]
    pub unreadable: bool,
    /// How far a message of this person got; none for the messages of others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<Delivery>,
    /// Why the relay refused a message of this person, which then waits to be retried or
    /// discarded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    /// The message this one answers, as this device knows it now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<Quote>,
    /// Forwarded from another room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forwarded: bool,
    /// When its author last edited it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<String>,
    /// Deleted for everyone: `text` is empty, and apps say so in its place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// The reactions by emoji, in the order each emoji first appeared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<ReactionCount>,
    /// Pinned for the room's members.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// Starred by this person.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starred: bool,
    /// Photos, videos, voice messages or files; `text` is then their caption.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<AttachmentView>,
    /// The text names every member; only a room admin's counts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mentions_all: bool,
    /// A poll, with its answers so far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<PollView>,
    /// An event, with its answers so far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<EventView>,
    /// What happened to the room, shown among its messages; such a message has no author.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemEvent>,
    /// When the message disappears, in milliseconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
    /// A preview of the text's first link, made by the sender's device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<LinkPreview>,
    /// A kind of message this version does not show; `text` holds what its sender wrote for
    /// versions like this one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsupported: bool,
}

impl Default for ChatMessage {
    fn default() -> Self {
        Self {
            room_id: String::new(),
            id: String::new(),
            seq: 0,
            sender_device_id: String::new(),
            author_name: String::new(),
            author_kind: DeviceKind::Human,
            text: String::new(),
            at: String::new(),
            own: false,
            shared: false,
            mentions: Vec::new(),
            unreadable: false,
            delivery: None,
            failure: None,
            reply_to: None,
            forwarded: false,
            edited_at: None,
            deleted: false,
            reactions: Vec::new(),
            pinned: false,
            starred: false,
            attachments: Vec::new(),
            mentions_all: false,
            poll: None,
            event: None,
            system: None,
            expires_at_ms: None,
            link_preview: None,
            unsupported: false,
        }
    }
}

/// What a reply shows of the message it answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    pub id: String,
    pub author_name: String,
    /// The start of its text on one line; empty when it was deleted.
    pub excerpt: String,
    /// This device holds the message, so a tap can jump to it.
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub deleted: bool,
}

/// How many members reacted to a message with one emoji, and whether this person is one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactionCount {
    pub emoji: String,
    pub count: u32,
    pub mine: bool,
}

/// How far a message of this person got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Delivery {
    /// Kept on this device, not taken by the relay yet.
    Pending,
    /// The relay refused it; it waits for the person.
    Failed,
    /// The relay took it.
    Sent,
    /// Every other member received it.
    Delivered,
    /// Every other member read it.
    Read,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingJoin {
    pub room_id: String,
    pub request_id: String,
    pub device_id: String,
    pub name: String,
    pub kind: DeviceKind,
    /// For a device asking to join the person's devices: the code its screen shows.
    #[serde(default)]
    pub code: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ClientEvent {
    /// A new text from another member. Wake agents on this one only.
    #[serde(rename_all = "camelCase")]
    Message { message: ChatMessage },
    #[serde(rename_all = "camelCase")]
    JoinedRoom { room: RoomInfo },
    #[serde(rename_all = "camelCase")]
    RoomUpdated { room: RoomInfo },
    #[serde(rename_all = "camelCase")]
    JoinRequested { request: PendingJoin },
    #[serde(rename_all = "camelCase")]
    JoinRejected { room_id: String, request_id: String },
    /// A join request of a room this device administers no longer waits: an admin let it in or
    /// declined it, on this device or another. Apps take its card down.
    #[serde(rename_all = "camelCase")]
    JoinClosed { room_id: String, request_id: String },
    #[serde(rename_all = "camelCase")]
    LeftRoom { room_id: String },
    #[serde(rename_all = "camelCase")]
    HistoryImported { room_id: String, count: u32, shared_by: String },
    #[serde(rename_all = "camelCase")]
    Connection { live: bool },
    /// The relay no longer knows this device, as after a relay reset: the stream stops, and the
    /// app sets the device aside and offers a new one.
    DeviceUnknown,
    /// The person's devices changed: one was linked or unlinked, or this device joined a person.
    #[serde(rename_all = "camelCase")]
    DevicesUpdated { devices: Vec<DeviceInfo> },
    /// A person invited this device to a room; it waits for an answer.
    #[serde(rename_all = "camelCase")]
    Invited { invitation: Invitation },
    /// The contact list changed, here or on another device of the person.
    #[serde(rename_all = "camelCase")]
    ContactsUpdated { contacts: Vec<Contact> },
    /// What a member of a room does now: online, away or working, typing, how far it read.
    #[serde(rename_all = "camelCase")]
    Activity { room_id: String, activity: Activity },
    /// A message of this person moved through the outbox: the relay took it, refused it, or it
    /// was retried. Apps replace the message of the same id.
    #[serde(rename_all = "camelCase")]
    Outgoing { message: ChatMessage },
    /// How far the other members of a room received and read: every message of this person up to
    /// `delivered_seq` shows delivered, up to `read_seq` read.
    #[serde(rename_all = "camelCase")]
    Delivery { room_id: String, delivered_seq: u64, read_seq: u64 },
    /// A message changed: edited, deleted, reacted to, pinned or starred, here or by another
    /// member. Apps replace the message of the same id.
    #[serde(rename_all = "camelCase")]
    MessageUpdated { message: ChatMessage },
    /// An attachment's bytes moved: `done` of `total` chunks sent or received.
    #[serde(rename_all = "camelCase")]
    Transfer { room_id: String, message_id: String, attachment_id: String, done: u32, total: u32 },
    /// Another member reacted to one of this person's messages, in a room that notifies it: apps
    /// show it as a notification, such as "Ada reacted 👍 to: Ship it?".
    #[serde(rename_all = "camelCase")]
    ReactionReceived { room_id: String, message_id: String, emoji: String, name: String, excerpt: String },
    /// Messages left the room by themselves, as disappearing messages do; apps drop them.
    #[serde(rename_all = "camelCase")]
    MessagesRemoved { room_id: String, ids: Vec<String> },
    /// The person's lists changed, here or on another of its devices.
    #[serde(rename_all = "camelCase")]
    ListsUpdated { lists: Vec<ChatList> },
    /// The relay refused a change this person made to a message; the message shows as before.
    /// `text` holds an edit's text, so the person keeps what they wrote.
    #[serde(rename_all = "camelCase")]
    ChangeRefused { room_id: String, message_id: String, change: String, text: Option<String>, reason: String },
    #[serde(rename_all = "camelCase")]
    Error { message: String },
}
