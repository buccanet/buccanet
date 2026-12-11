//! The relay and its devices: registration, what the relay publishes about itself, and the day
//! credentials.

use serde::{Deserialize, Serialize};

use crate::certificate::DeviceCertificate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceKind {
    Human,
    Agent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterDevice {
    /// Ed25519 public key that signs this device's MLS messages.
    #[serde(with = "crate::b64")]
    pub public_key: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRegistered {
    pub device_id: String,
    pub token: String,
    pub certificate: DeviceCertificate,
}

/// The limits a relay counts credential presentations against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    /// Posts per device and minute in a listed room.
    pub post_listed: u32,
    /// Posts per device and minute in any other room.
    pub post: u32,
    /// Join requests per device, room and day.
    pub join: u32,
    /// Rooms a device creates per day.
    pub create: u32,
    /// A sealed message spends one presentation per this many bytes, rounded up.
    pub bytes_per_presentation: u32,
    /// Mailboxes a device opens per day.
    #[serde(default = "default_mailboxes")]
    pub mailbox: u32,
    /// Letters a device posts to one mailbox per day.
    #[serde(default = "default_letters")]
    pub letter: u32,
    /// One time friend names a device leaves per day (`crate::handle`).
    #[serde(default = "default_handles")]
    pub handle: u32,
    /// One time friend names a device claims per day.
    #[serde(default = "default_handle_claims")]
    pub handle_claim: u32,
    /// Presentations per device and minute for the chunks of attachments in a room that is not
    /// listed; 0 for a relay without a media pace, where chunks count in the posting pace.
    #[serde(default)]
    pub media: u32,
}

/// The limits of a relay that listed none, before mailboxes.
fn default_mailboxes() -> u32 {
    3
}

fn default_letters() -> u32 {
    10
}

/// The limits of a relay that listed none, before friend names.
fn default_handles() -> u32 {
    5
}

fn default_handle_claims() -> u32 {
    10
}

/// What a relay publishes about itself: the keys clients check its signatures with.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayInfo {
    /// Ed25519 key that signs device certificates.
    #[serde(with = "crate::b64")]
    pub certificate_key: Vec<u8>,
    /// The public issuing key of the day credentials.
    #[serde(with = "crate::b64")]
    pub credential_key: Vec<u8>,
    pub limits: Limits,
    /// What this relay serves beyond rooms, joins and listings (`features`).
    #[serde(default)]
    pub features: Vec<String>,
    /// The push gateway's HPKE key that wake handles are sealed to, when the relay wakes
    /// devices (`features::WAKES`, `crate::wake`).
    #[serde(default, with = "crate::b64::option", skip_serializing_if = "Option::is_none")]
    pub wake_key: Option<Vec<u8>>,
}

/// Names a relay lists in `RelayInfo::features`.
pub mod features {
    /// `POST /signals` and `StreamRecord::Signal`.
    pub const SIGNALS: &str = "signals";
    /// `POST /mailboxes`, `POST /letters` and `StreamRecord::Letter`.
    pub const MAILBOXES: &str = "mailboxes";
    /// `POST /handles` and `POST /handles/claim` (`crate::handle`).
    pub const HANDLES: &str = "handles";
    /// `POST /devices/me/delete`: the relay deletes what it holds under a device.
    pub const DELETION: &str = "deletion";
    /// `POST /reports` (`crate::report`).
    pub const REPORTS: &str = "reports";
    /// `POST /wakes/room`, `POST /wakes/mailbox`, `POST /wakes/delete`, the `wake` of a join
    /// request and `POST /mailboxes/letters` (`crate::wake`).
    pub const WAKES: &str = "wakes";
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IssueCredential {
    #[serde(with = "crate::b64")]
    pub request: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialIssued {
    #[serde(with = "crate::b64")]
    pub reply: Vec<u8>,
    /// Days since the Unix epoch, in UTC, that the credential holds for.
    pub day: u64,
}
