//! Records and enums as foreign languages see them.

use buccanet_sdk as sdk;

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
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct ChatMessage {
    pub room_id: String,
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

/// A friend name this person left on the relay, such as `@funnyMonkey`, for its first claim.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Handle {
    pub name: String,
    /// When the relay deletes it unclaimed, RFC 3339.
    pub expires_at: String,
}

impl From<sdk::Handle> for Handle {
    fn from(h: sdk::Handle) -> Self {
        Self { name: h.name, expires_at: h.expires_at }
    }
}

/// Why a person is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ReportReason {
    Spam,
    Harassment,
    SexualContent,
    Violence,
    IllegalContent,
    Other,
}

impl From<ReportReason> for sdk::ReportReason {
    fn from(reason: ReportReason) -> Self {
        match reason {
            ReportReason::Spam => sdk::ReportReason::Spam,
            ReportReason::Harassment => sdk::ReportReason::Harassment,
            ReportReason::SexualContent => sdk::ReportReason::SexualContent,
            ReportReason::Violence => sdk::ReportReason::Violence,
            ReportReason::IllegalContent => sdk::ReportReason::IllegalContent,
            ReportReason::Other => sdk::ReportReason::Other,
        }
    }
}

/// A report of a person: `subject` is a person id, or the device id of a member of `room_id`;
/// `message_seqs` are the seqs of the messages of `room_id` to quote.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Report {
    pub room_id: Option<String>,
    pub subject: String,
    pub reason: ReportReason,
    pub details: Option<String>,
    pub message_seqs: Vec<u64>,
}

impl From<Report> for sdk::Report {
    fn from(r: Report) -> Self {
        Self { room_id: r.room_id, subject: r.subject, reason: r.reason.into(), details: r.details, message_seqs: r.message_seqs }
    }
}

/// A device of this person.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DeviceInfo {
    pub device_id: String,
    pub name: String,
    pub this_device: bool,
}

impl From<sdk::DeviceInfo> for DeviceInfo {
    fn from(d: sdk::DeviceInfo) -> Self {
        Self { device_id: d.device_id, name: d.name, this_device: d.this_device }
    }
}

/// A person chosen as a contact.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Contact {
    pub person_id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub devices: Vec<String>,
    pub blocked: bool,
    /// The photo id of the first of the person's devices that has one.
    pub photo: Option<String>,
}

impl From<sdk::Contact> for Contact {
    fn from(c: sdk::Contact) -> Self {
        Self { person_id: c.person_id, name: c.name, kind: c.kind.into(), devices: c.devices, blocked: c.blocked, photo: c.photo }
    }
}

/// An invitation from a person who is not a contact, waiting for an answer.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Invitation {
    pub letter_id: String,
    pub person_id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub room_id: String,
    pub direct: bool,
    pub title: Option<String>,
}

impl From<sdk::Invitation> for Invitation {
    fn from(i: sdk::Invitation) -> Self {
        Self {
            letter_id: i.letter_id,
            person_id: i.person_id,
            name: i.name,
            kind: i.kind.into(),
            room_id: i.room_id,
            direct: i.direct,
            title: i.title,
        }
    }
}

/// What this device shares; each is reciprocal.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct Privacy {
    pub share_typing: bool,
    pub share_read: bool,
    pub share_presence: bool,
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

impl From<sdk::Privacy> for Privacy {
    fn from(p: sdk::Privacy) -> Self {
        Self { share_typing: p.share_typing, share_read: p.share_read, share_presence: p.share_presence }
    }
}

impl From<Privacy> for sdk::Privacy {
    fn from(p: Privacy) -> Self {
        Self { share_typing: p.share_typing, share_read: p.share_read, share_presence: p.share_presence }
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
        }
    }
}

impl From<sdk::ChatMessage> for ChatMessage {
    fn from(m: sdk::ChatMessage) -> Self {
        Self {
            room_id: m.room_id,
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
