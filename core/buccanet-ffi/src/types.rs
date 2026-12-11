//! Records and enums as foreign languages see them.

use buccanet_sdk as sdk;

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
    /// When the room last had a message, or was created or joined, in milliseconds since the
    /// epoch. `rooms()` lists the most recent first.
    pub last_activity_ms: u64,
    /// The newest message, for the room list's preview.
    pub last_message: Option<ChatMessage>,
    /// What the person started writing here and has not sent.
    pub draft: Option<String>,
}

/// A page of a room's history, oldest first, and whether older messages remain before it.
#[derive(Debug, Clone, uniffi::Record)]
pub struct MessagePage {
    pub messages: Vec<ChatMessage>,
    pub more_before: bool,
}

impl From<sdk::MessagePage> for MessagePage {
    fn from(page: sdk::MessagePage) -> Self {
        Self { messages: page.messages.into_iter().map(Into::into).collect(), more_before: page.more_before }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ChatMessage {
    pub room_id: String,
    /// Names the message in its room; lists key by it, since an outbox message has no seq yet.
    pub id: String,
    /// The place in the room's log; 0 while the message waits in the outbox.
    pub seq: u64,
    pub sender_device_id: String,
    pub author_name: String,
    pub author_kind: DeviceKind,
    pub text: String,
    pub at: String,
    pub own: bool,
    pub shared: bool,
    /// The members the text names with `@`, by device id.
    pub mentions: Vec<String>,
    /// This device could not decrypt the message: `text` says so in place of its content.
    pub unreadable: bool,
    /// How far a message of this person got; none for the messages of others.
    pub delivery: Option<Delivery>,
    /// Why the relay refused a message of this person.
    pub failure: Option<String>,
}

/// How far a message of this person got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Delivery {
    Pending,
    Failed,
    Sent,
    Delivered,
    Read,
}

impl From<Delivery> for sdk::Delivery {
    fn from(d: Delivery) -> Self {
        match d {
            Delivery::Pending => sdk::Delivery::Pending,
            Delivery::Failed => sdk::Delivery::Failed,
            Delivery::Sent => sdk::Delivery::Sent,
            Delivery::Delivered => sdk::Delivery::Delivered,
            Delivery::Read => sdk::Delivery::Read,
        }
    }
}

impl From<sdk::Delivery> for Delivery {
    fn from(d: sdk::Delivery) -> Self {
        match d {
            sdk::Delivery::Pending => Delivery::Pending,
            sdk::Delivery::Failed => Delivery::Failed,
            sdk::Delivery::Sent => Delivery::Sent,
            sdk::Delivery::Delivered => Delivery::Delivered,
            sdk::Delivery::Read => Delivery::Read,
        }
    }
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
    LeftRoom {
        room_id: String,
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
        Self { device_id: a.device_id, presence, typing: a.typing, read_seq: a.read_seq, step: a.step }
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
            last_activity_ms: r.last_activity_ms,
            last_message: r.last_message.map(Into::into),
            draft: r.draft,
        }
    }
}

impl From<sdk::ChatMessage> for ChatMessage {
    fn from(m: sdk::ChatMessage) -> Self {
        Self {
            room_id: m.room_id,
            id: m.id,
            seq: m.seq,
            sender_device_id: m.sender_device_id,
            author_name: m.author_name,
            author_kind: m.author_kind.into(),
            text: m.text,
            at: m.at,
            own: m.own,
            shared: m.shared,
            mentions: m.mentions,
            unreadable: m.unreadable,
            delivery: m.delivery.map(Into::into),
            failure: m.failure,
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
            sdk::ClientEvent::LeftRoom { room_id } => ClientEvent::LeftRoom { room_id },
            sdk::ClientEvent::HistoryImported { room_id, count, shared_by } => ClientEvent::HistoryImported { room_id, count, shared_by },
            sdk::ClientEvent::Connection { live } => ClientEvent::Connection { live },
            sdk::ClientEvent::DeviceUnknown => ClientEvent::DeviceUnknown,
            sdk::ClientEvent::Activity { room_id, activity } => ClientEvent::Activity { room_id, activity: activity.into() },
            sdk::ClientEvent::Outgoing { message } => ClientEvent::Outgoing { message: message.into() },
            sdk::ClientEvent::Delivery { room_id, delivered_seq, read_seq } => ClientEvent::Delivery { room_id, delivered_seq, read_seq },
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
