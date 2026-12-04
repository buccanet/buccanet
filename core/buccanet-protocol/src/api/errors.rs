//! How the relay refuses: an error body with a stable code.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
    pub message: String,
}

/// Stable error codes a client can branch on.
pub mod codes {
    /// The bearer token is missing or malformed.
    pub const UNAUTHORIZED: &str = "unauthorized";
    /// The bearer token is well formed but names no device: the relay forgot the device, so the
    /// client registers again instead of retrying.
    pub const DEVICE_UNKNOWN: &str = "device_unknown";
    /// The access token or the admin signature does not hold for this room and epoch.
    pub const FORBIDDEN: &str = "forbidden";
    pub const NOT_FOUND: &str = "not_found";
    pub const INVALID_INPUT: &str = "invalid_input";
    pub const STALE_EPOCH: &str = "stale_epoch";
    /// The entries of the epoch asked expired; the member asks to join again.
    pub const GONE_EPOCH: &str = "gone_epoch";
    pub const ROOM_FULL: &str = "room_full";
    pub const RATE_LIMITED: &str = "rate_limited";
    /// The credential presented is for another day; the client gets today's.
    pub const CREDENTIAL_EXPIRED: &str = "credential_expired";
    /// A presentation does not check out, such as one made for a limit the room no longer has:
    /// the client reads the room again and presents anew.
    pub const PRESENTATION_REFUSED: &str = "presentation_refused";
    pub const INVITE_EXPIRED: &str = "invite_expired";
    pub const STALE_STATE: &str = "stale_state";
    /// A friend name with this id is live already: the client draws another name.
    pub const HANDLE_TAKEN: &str = "handle_taken";
    /// No friend name with this id is live: it was never made, was claimed already or expired.
    pub const HANDLE_UNKNOWN: &str = "handle_unknown";
    /// The relay runs a newer protocol than the client: the client updates Buccanet.
    pub const UPGRADE_REQUIRED: &str = "upgrade_required";
    pub const INTERNAL: &str = "internal";
}
