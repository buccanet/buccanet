//! Wakes: how a relay wakes a device whose app is closed. A device leaves a wake handle for each
//! room it is in, for its mailbox and inside each join request. A handle holds the device's push
//! token sealed with HPKE to the push gateway's key, so neither the relay nor a copy of its
//! database can read the token or tie two handles of one device together. When something arrives,
//! the relay hands the sealed handles to the gateway without the room, and the gateway, which
//! never learns the room, opens them and asks Firebase or Apple to wake the device. The push
//! carries nothing of what arrived: the woken app syncs and decrypts on the device.

use serde::{Deserialize, Serialize};

use crate::api::Access;
use crate::crypto::{self, CryptoError, Sealed};
use crate::mailbox::WatchMailbox;

const WAKE_LABEL: &[u8] = b"buccanet wake v1\0";

/// Bytes of a handle id.
pub const HANDLE_ID_BYTES: usize = 16;
/// Bytes of the secret that replaces or deletes a handle.
pub const SECRET_BYTES: usize = 32;
/// The largest sealed push target a relay keeps.
pub const SEALED_WAKE_MAX: usize = 2048;
/// Days a handle lasts unless its device registers it again.
pub const WAKE_DAYS: u64 = 30;
/// Handles a room holds beyond its member limit, for devices that registered again.
pub const WAKES_OVER_MEMBERS: u32 = 8;
/// The shortest time between two wakes of one handle, in seconds.
pub const MIN_INTERVAL_SECS: u32 = 30;
/// Wakes the relay hands the gateway in one request at most.
pub const WAKES_PER_BATCH: usize = 500;

/// The push service that reaches a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Platform {
    /// Firebase Cloud Messaging, for Android.
    Fcm,
    /// Apple Push Notification service, production.
    Apns,
    /// Apple Push Notification service, for development builds.
    ApnsSandbox,
}

/// Where a device receives its pushes: what a handle seals for the gateway.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushTarget {
    pub platform: Platform,
    /// Apple's device token in hex, or the app's Firebase installation ID.
    pub token: String,
}

/// Seals a push target to the gateway's key. Every seal is fresh, so two handles of one device
/// share no bytes.
pub fn seal(wake_key: &[u8], target: &PushTarget) -> Result<Vec<u8>, CryptoError> {
    let plaintext = serde_json::to_vec(target).map_err(|_| CryptoError::Provider)?;
    let sealed = crypto::seal(wake_key, WAKE_LABEL, &plaintext)?;
    serde_json::to_vec(&sealed).map_err(|_| CryptoError::Provider)
}

/// Opens a sealed push target with the gateway's private key.
pub fn open(wake_private: &[u8], bytes: &[u8]) -> Result<PushTarget, CryptoError> {
    let sealed: Sealed = serde_json::from_slice(bytes).map_err(|_| CryptoError::Open)?;
    let plaintext = crypto::open(wake_private, WAKE_LABEL, &sealed)?;
    serde_json::from_slice(&plaintext).map_err(|_| CryptoError::Open)
}

/// How often a room wakes a device: the person's choice for that room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationLevel {
    /// A wake for every message, with `MIN_INTERVAL_SECS` between two.
    #[default]
    Every,
    /// At most one wake every 10 minutes.
    TenMinutes,
    /// At most one wake an hour.
    Hourly,
    /// No wake at all: the device keeps no handle in the room.
    Off,
    /// Only messages that name the person, answer it or name everyone notify. The room still wakes
    /// for every message so a phone can decrypt and choose; a generic Apple alert cannot.
    Mentions,
}

impl NotificationLevel {
    /// The seconds a handle waits between two wakes, or nothing when the room never wakes.
    pub fn interval(self) -> Option<u32> {
        match self {
            NotificationLevel::Every | NotificationLevel::Mentions => Some(MIN_INTERVAL_SECS),
            NotificationLevel::TenMinutes => Some(600),
            NotificationLevel::Hourly => Some(3600),
            NotificationLevel::Off => None,
        }
    }
}

/// What woke a device, which picks the words of a generic Apple alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WakeKind {
    Message,
    JoinRequest,
    Invitation,
    /// An admin answered this device's join request.
    Decision,
}

/// A handle as its device leaves it with the relay.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeHandle {
    #[serde(with = "crate::b64")]
    pub handle_id: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
    /// SHA-256 of the secret that replaces or deletes the handle.
    #[serde(with = "crate::b64")]
    pub secret_hash: Vec<u8>,
    /// Seconds between two wakes, `MIN_INTERVAL_SECS` at least.
    pub interval: u32,
}

/// `POST /wakes/room`: a member leaves a handle in a room, under the room's current access.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterRoomWake {
    pub room_id: String,
    #[serde(flatten)]
    pub access: Access,
    pub handle: WakeHandle,
}

/// `POST /wakes/mailbox`: the owner of a mailbox leaves a handle for it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterMailboxWake {
    #[serde(flatten)]
    pub mailbox: WatchMailbox,
    pub handle: WakeHandle,
}

/// `POST /wakes/delete`: the device that left a handle takes it back.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteWake {
    #[serde(with = "crate::b64")]
    pub handle_id: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub secret: Vec<u8>,
}

/// One wake the relay hands the gateway: no room, no mailbox, no request.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wake {
    #[serde(with = "crate::b64")]
    pub handle_id: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
    pub kind: WakeKind,
}

/// The gateway's `POST /wake` body.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeBatch {
    pub wakes: Vec<Wake>,
}

/// The gateway's answer: the handles whose push token Firebase or Apple no longer knows, which
/// the relay deletes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WakeOutcome {
    #[serde(with = "crate::b64::list")]
    pub gone: Vec<Vec<u8>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_target_opens_with_the_gateway_key_only_and_two_seals_differ() {
        let (private, public) = crypto::new_hpke_key().unwrap();
        let target = PushTarget { platform: Platform::Fcm, token: "token".into() };
        let first = seal(&public, &target).unwrap();
        assert_eq!(open(&private, &first).unwrap(), target);
        assert_ne!(seal(&public, &target).unwrap(), first, "each seal is fresh");
        let (stranger, _) = crypto::new_hpke_key().unwrap();
        assert_eq!(open(&stranger, &first), Err(CryptoError::Open));
    }

    #[test]
    fn every_level_but_off_waits_at_least_the_floor_between_two_wakes() {
        assert_eq!(NotificationLevel::Every.interval(), Some(MIN_INTERVAL_SECS));
        assert_eq!(NotificationLevel::TenMinutes.interval(), Some(600));
        assert_eq!(NotificationLevel::Hourly.interval(), Some(3600));
        assert_eq!(NotificationLevel::Off.interval(), None);
        assert_eq!(serde_json::to_string(&Platform::ApnsSandbox).unwrap(), "\"apnsSandbox\"");
    }
}
