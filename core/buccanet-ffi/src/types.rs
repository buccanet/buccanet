//! Records and enums as foreign languages see them.

use buccanet_sdk as sdk;

pub use crate::messages::{ChatMessage, Quote};

use crate::people::{Contact, DeviceInfo, Invitation};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DeviceKind {
    Human,
    Agent,
}

impl From<sdk::DeviceKind> for DeviceKind {
    fn from(kind: sdk::DeviceKind) -> Self {
        match kind {
            sdk::DeviceKind::Human => DeviceKind::Human,
            sdk::DeviceKind::Agent => DeviceKind::Agent,
        }
    }
}

impl From<DeviceKind> for sdk::DeviceKind {
    fn from(kind: DeviceKind) -> Self {
        match kind {
            DeviceKind::Human => sdk::DeviceKind::Human,
            DeviceKind::Agent => sdk::DeviceKind::Agent,
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RoomPolicy {
    pub approval: bool,
    pub max_members: u32,
    pub agent_burst: u32,
}

impl From<sdk::RoomPolicy> for RoomPolicy {
    fn from(policy: sdk::RoomPolicy) -> Self {
        Self { approval: policy.approval, max_members: policy.max_members, agent_burst: policy.agent_burst }
    }
}

impl From<RoomPolicy> for sdk::RoomPolicy {
    fn from(policy: RoomPolicy) -> Self {
        Self { approval: policy.approval, max_members: policy.max_members, agent_burst: policy.agent_burst }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct MemberInfo {
    pub device_id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub admin: bool,
    /// The person this device belongs to, once its card is known.
    pub person_id: Option<String>,
    /// The member's photo id; `photo(id)` returns the image.
    pub photo: Option<String>,
    /// The person silenced this member in the room.
    pub silenced: bool,
    /// A device of this person: this one or another on its roster.
    pub own: bool,
    /// Checked by its safety number.
    pub verified: bool,
    /// Another person with a mailbox, whom this device can invite into a new room.
    pub invitable: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RoomInfo {
    pub room_id: String,
    pub title: Option<String>,
    pub policy: RoomPolicy,
    pub members: Vec<MemberInfo>,
    pub admin: bool,
    pub last_seq: u64,
    /// What the room admin asks of every member, and its version (0 before any).
    pub rules: Option<String>,
    pub rules_version: u32,
    /// The last seq the person read, and the texts of others after it.
    pub read_seq: u64,
    pub unread: u32,
    /// The other person, when the room is a direct chat.
    pub peer: Option<String>,
    /// The person's own devices room, kept out of room lists.
    pub devices: bool,
    /// How often the room wakes this device and notifies the person.
    pub notifications: crate::notifications::NotificationLevel,
    /// The person chose this room's level; otherwise it follows its category's.
    pub notifications_chosen: bool,
    /// A direct chat whose other person is not a contact: show a calm warning with Add and Block.
    pub stranger: bool,
    /// The other person's name in a direct chat, from its card, to name the chat before it joins.
    pub peer_name: Option<String>,
    /// In a direct chat, the other person left it; `open_direct` starts a fresh chat.
    pub peer_left: bool,
    /// When the room last had a message, or was created or joined, in milliseconds since the
    /// epoch. `rooms()` lists the most recent first.
    pub last_activity_ms: u64,
    /// The newest message, for the room list's preview.
    pub last_message: Option<ChatMessage>,
    /// What the person started writing here and has not sent.
    pub draft: Option<String>,
    /// The message the draft answers, so the reply comes back with its text.
    pub draft_reply: Option<Quote>,
    /// The messages pinned for the room's members, oldest pin first.
    pub pinned: Vec<Quote>,
    /// When the person pinned the room; `rooms()` lists pinned rooms first.
    pub pinned_at_ms: Option<u64>,
    /// Out of the main list, in the archive.
    pub archived: bool,
    /// Marked unread by the person as a reminder.
    pub marked_unread: bool,
    /// Behind the device's own unlock: hide its previews and notifications' content.
    pub locked: bool,
    /// The ids of the person's lists the room belongs to.
    pub lists: Vec<String>,
    pub description: Option<String>,
    /// The id of the room's photo; `room_photo` returns its image.
    pub photo: Option<String>,
    /// Only admins write; show an explanation in place of the composer when `may_write` is false.
    pub admins_only: bool,
    /// Seconds after which new messages disappear; 0 keeps them.
    pub disappearing_secs: u32,
    pub share_history: bool,
    pub may_write: bool,
    /// Unread messages that name the person, name everyone or answer it, and the first to jump to.
    pub unread_mentions: u32,
    pub first_unread_mention: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PendingJoin {
    pub room_id: String,
    pub request_id: String,
    pub device_id: String,
    pub name: String,
    pub kind: DeviceKind,
    /// For a device asking to join the person's devices: the code its screen shows.
    pub code: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct JoinPending {
    pub room_id: String,
    pub request_id: String,
    /// The room's name as the invitation gave it, when it named one.
    pub title: Option<String>,
}

impl From<sdk::JoinPending> for JoinPending {
    fn from(p: sdk::JoinPending) -> Self {
        Self { room_id: p.room_id, request_id: p.request_id, title: p.title }
    }
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum ClientEvent {
    Message {
        message: ChatMessage,
    },
    JoinedRoom {
        room: RoomInfo,
    },
    RoomUpdated {
        room: RoomInfo,
    },
    JoinRequested {
        request: PendingJoin,
    },
    JoinRejected {
        room_id: String,
        request_id: String,
    },
    /// A join request of a room this device administers no longer waits: take its card down.
    JoinClosed {
        room_id: String,
        request_id: String,
    },
    /// This device is out of a room. `unsent` holds the texts it still had to send there, the
    /// draft included, for the app to offer back.
    LeftRoom {
        room_id: String,
        title: Option<String>,
        unsent: Vec<String>,
    },
    HistoryImported {
        room_id: String,
        count: u32,
        shared_by: String,
    },
    Connection {
        live: bool,
    },
    DeviceUnknown,
    Activity {
        room_id: String,
        activity: Activity,
    },
    /// A message of this person moved through the outbox; replace the message of the same id.
    Outgoing {
        message: ChatMessage,
    },
    /// Every message of this person up to `delivered_seq` shows delivered, up to `read_seq` read.
    Delivery {
        room_id: String,
        delivered_seq: u64,
        read_seq: u64,
    },
    /// A message changed: edited, deleted, reacted to, pinned or starred. Replace it by id.
    MessageUpdated {
        message: ChatMessage,
    },
    /// An attachment's bytes moved: `done` of `total` chunks sent or received.
    Transfer {
        room_id: String,
        message_id: String,
        attachment_id: String,
        done: u32,
        total: u32,
    },
    /// Another member reacted to one of this person's messages; show it as a notification.
    ReactionReceived {
        room_id: String,
        message_id: String,
        emoji: String,
        name: String,
        excerpt: String,
    },
    /// Messages left the room by themselves, as disappearing messages do; drop them.
    MessagesRemoved {
        room_id: String,
        ids: Vec<String>,
    },
    /// The person's lists changed, here or on another of its devices.
    ListsUpdated {
        lists: Vec<crate::organizing::ChatList>,
    },
    /// The relay refused a change of this person; `text` holds an edit's text.
    ChangeRefused {
        room_id: String,
        message_id: String,
        change: String,
        text: Option<String>,
        reason: String,
    },
    ContactsUpdated {
        contacts: Vec<Contact>,
    },
    Invited {
        invitation: Invitation,
    },
    DevicesUpdated {
        devices: Vec<DeviceInfo>,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Presence {
    Online,
    Away,
    Working,
    Offline,
}

/// What a member of a room does now.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Activity {
    pub device_id: String,
    pub presence: Presence,
    pub typing: bool,
    /// Recording a voice message, shown apart from typing.
    pub recording: bool,
    pub read_seq: Option<u64>,
    /// What an agent at work does now, while it shows working.
    pub step: Option<String>,
}

impl From<sdk::Activity> for Activity {
    fn from(a: sdk::Activity) -> Self {
        let presence = match a.presence {
            sdk::Presence::Online => Presence::Online,
            sdk::Presence::Away => Presence::Away,
            sdk::Presence::Working => Presence::Working,
            sdk::Presence::Offline => Presence::Offline,
        };
        Self { device_id: a.device_id, presence, typing: a.typing, recording: a.recording, read_seq: a.read_seq, step: a.step }
    }
}

impl From<sdk::MemberInfo> for MemberInfo {
    fn from(m: sdk::MemberInfo) -> Self {
        Self {
            device_id: m.device_id,
            name: m.name,
            kind: m.kind.into(),
            admin: m.admin,
            person_id: m.person_id,
            photo: m.photo,
            silenced: m.silenced,
            own: m.own,
            verified: m.verified,
            invitable: m.invitable,
        }
    }
}

impl From<sdk::RoomInfo> for RoomInfo {
    fn from(r: sdk::RoomInfo) -> Self {
        Self {
            room_id: r.room_id,
            title: r.title,
            policy: r.policy.into(),
            members: r.members.into_iter().map(Into::into).collect(),
            admin: r.admin,
            last_seq: r.last_seq,
            rules_version: r.rules.as_ref().map_or(0, |rules| rules.version),
            rules: r.rules.map(|rules| rules.text),
            read_seq: r.read_seq,
            unread: r.unread,
            peer: r.peer,
            devices: r.devices,
            notifications: r.notifications.into(),
            notifications_chosen: r.notifications_chosen,
            stranger: r.stranger,
            peer_name: r.peer_name,
            peer_left: r.peer_left,
            last_activity_ms: r.last_activity_ms,
            last_message: r.last_message.map(Into::into),
            draft: r.draft,
            draft_reply: r.draft_reply.map(Into::into),
            pinned: r.pinned.into_iter().map(Into::into).collect(),
            pinned_at_ms: r.pinned_at_ms,
            archived: r.archived,
            marked_unread: r.marked_unread,
            locked: r.locked,
            lists: r.lists,
            description: r.description,
            photo: r.photo,
            admins_only: r.admins_only,
            disappearing_secs: r.disappearing_secs,
            share_history: r.share_history,
            may_write: r.may_write,
            unread_mentions: r.unread_mentions,
            first_unread_mention: r.first_unread_mention,
        }
    }
}

impl From<sdk::PendingJoin> for PendingJoin {
    fn from(p: sdk::PendingJoin) -> Self {
        Self { room_id: p.room_id, request_id: p.request_id, device_id: p.device_id, name: p.name, kind: p.kind.into(), code: p.code }
    }
}

impl From<sdk::ClientEvent> for ClientEvent {
    fn from(event: sdk::ClientEvent) -> Self {
        match event {
            sdk::ClientEvent::Message { message } => ClientEvent::Message { message: message.into() },
            sdk::ClientEvent::JoinedRoom { room } => ClientEvent::JoinedRoom { room: room.into() },
            sdk::ClientEvent::RoomUpdated { room } => ClientEvent::RoomUpdated { room: room.into() },
            sdk::ClientEvent::JoinRequested { request } => ClientEvent::JoinRequested { request: request.into() },
            sdk::ClientEvent::JoinRejected { room_id, request_id } => ClientEvent::JoinRejected { room_id, request_id },
            sdk::ClientEvent::JoinClosed { room_id, request_id } => ClientEvent::JoinClosed { room_id, request_id },
            sdk::ClientEvent::LeftRoom { room_id, title, unsent } => ClientEvent::LeftRoom { room_id, title, unsent },
            sdk::ClientEvent::HistoryImported { room_id, count, shared_by } => ClientEvent::HistoryImported { room_id, count, shared_by },
            sdk::ClientEvent::Connection { live } => ClientEvent::Connection { live },
            sdk::ClientEvent::DeviceUnknown => ClientEvent::DeviceUnknown,
            sdk::ClientEvent::Activity { room_id, activity } => ClientEvent::Activity { room_id, activity: activity.into() },
            sdk::ClientEvent::Outgoing { message } => ClientEvent::Outgoing { message: message.into() },
            sdk::ClientEvent::Delivery { room_id, delivered_seq, read_seq } => ClientEvent::Delivery { room_id, delivered_seq, read_seq },
            sdk::ClientEvent::MessageUpdated { message } => ClientEvent::MessageUpdated { message: message.into() },
            sdk::ClientEvent::Transfer { room_id, message_id, attachment_id, done, total } => {
                ClientEvent::Transfer { room_id, message_id, attachment_id, done, total }
            }
            sdk::ClientEvent::MessagesRemoved { room_id, ids } => ClientEvent::MessagesRemoved { room_id, ids },
            sdk::ClientEvent::ReactionReceived { room_id, message_id, emoji, name, excerpt } => {
                ClientEvent::ReactionReceived { room_id, message_id, emoji, name, excerpt }
            }
            sdk::ClientEvent::ListsUpdated { lists } => ClientEvent::ListsUpdated { lists: lists.into_iter().map(Into::into).collect() },
            sdk::ClientEvent::ChangeRefused { room_id, message_id, change, text, reason } => {
                ClientEvent::ChangeRefused { room_id, message_id, change, text, reason }
            }
            sdk::ClientEvent::Invited { invitation } => ClientEvent::Invited { invitation: invitation.into() },
            sdk::ClientEvent::DevicesUpdated { devices } => {
                ClientEvent::DevicesUpdated { devices: devices.into_iter().map(Into::into).collect() }
            }
            sdk::ClientEvent::ContactsUpdated { contacts } => {
                ClientEvent::ContactsUpdated { contacts: contacts.into_iter().map(Into::into).collect() }
            }
            sdk::ClientEvent::Error { message } => ClientEvent::Error { message },
        }
    }
}
