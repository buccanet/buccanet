//! What the devices of one person tell each other in their private room (a room of the `devices`
//! kind): linking a new device to the person's roster, the person's secrets for that device, the
//! changes of its contacts and settings, the rooms a new device joins, and the invitations already
//! answered.
//! These travel as `devices` envelopes, sealed by MLS like every message.

use serde::{Deserialize, Serialize};

use crate::certificate::DeviceCertificate;
use crate::person::{PersonCard, RosterLink};

/// A change of one contact; the newest change of each person wins (its Lamport time, then the
/// device that made it). `removed` says whether the person is out of the contacts and `blocked`
/// whether its invitations are dropped, each on its own, so lifting a block leaves the contact as
/// it stood. A block written before the two were apart also set `removed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContactEntry {
    pub card: PersonCard,
    pub lamport: u64,
    pub changed_by: String,
    pub removed: bool,
    pub blocked: bool,
}

/// What a device needs to act as the person: its roster, the key invitations are sealed to, and
/// the mailbox where they wait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonSecrets {
    pub chain: Vec<RosterLink>,
    #[serde(with = "crate::b64")]
    pub invite_private: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub invite_public: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::b64::option")]
    pub mailbox_id: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::b64::option")]
    pub mailbox_secret: Option<Vec<u8>>,
    pub version: u64,
    /// The relay's certificate of each device, which every card of the person carries.
    #[serde(default)]
    pub certificates: Vec<DeviceCertificate>,
}

/// One of the person's own settings, shared by its devices: a key, its value, and when it
/// changed. The newest change of each key wins (its Lamport time, then the device that made it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefEntry {
    pub key: String,
    pub value: serde_json::Value,
    pub lamport: u64,
    pub changed_by: String,
}

/// Most settings one devices message carries.
pub const PREFS_MAX: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomInvite {
    pub room_id: String,
    pub invite: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DevicesMessage {
    /// The person's roster, and the link that adds the new device, signed by a device listed:
    /// the new device signs the same link to accept it.
    #[serde(rename_all = "camelCase")]
    RosterProposal { chain: Vec<RosterLink>, link: RosterLink },
    /// The new device's signature over the proposed link.
    #[serde(rename_all = "camelCase")]
    RosterSigned {
        version: u64,
        #[serde(with = "crate::b64")]
        signature: Vec<u8>,
    },
    /// The person's secrets, after a device was linked or unlinked.
    Secrets(Box<PersonSecrets>),
    /// Contact changes, or every contact when a device was linked.
    Contacts { entries: Vec<(String, ContactEntry)> },
    /// Rooms of the person a new device joins: its direct chats.
    JoinThese { rooms: Vec<RoomInvite> },
    /// An invitation one device answered; the others drop it.
    #[serde(rename_all = "camelCase")]
    Answered { letter_id: String },
    /// A member the person silenced or heard again in a room: a person id, or a device id for a
    /// member with no person card.
    #[serde(rename_all = "camelCase")]
    Silenced { room_id: String, member: String, silenced: bool },
    /// Changes of the person's own settings, or all of them when a device was linked.
    Prefs { entries: Vec<PrefEntry> },
    #[serde(other)]
    Unknown,
}
