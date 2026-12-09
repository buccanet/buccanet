//! What a host app sees: rooms, messages and the events that change them.

use buccanet_protocol::api::{DeviceKind, RoomPolicy};
use buccanet_protocol::envelope::RoomRules;
use buccanet_protocol::wake::NotificationLevel;
use serde::{Deserialize, Serialize};

pub use crate::activity::{Activity, Presence};
pub use crate::contacts::Contact;
pub use crate::devices::DeviceInfo;
pub use crate::direct::Invitation;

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
    pub seq: u64,
    pub sender_device_id: String,
    pub author_name: String,
    pub author_kind: DeviceKind,
    pub text: String,
    pub at: String,
    /// Sent by this device.
    pub own: bool,
    /// Imported from a history share made by another member.
    pub shared: bool,
    /// The members the text names with `@`, by device id.
    #[serde(default)]
    pub mentions: Vec<String>,
    /// This device could not decrypt the message: `text` says so in place of its content.
    #[serde(default)]
    pub unreadable: bool,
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
    #[serde(rename_all = "camelCase")]
    Error { message: String },
}
