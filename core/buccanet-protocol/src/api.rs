//! Request and response bodies of the relay HTTP API v2.
//!
//! Three kinds of authority reach the relay, and none of them names a member of a room:
//! 1. a device token, only to register, to obtain the day's credential and to open a stream;
//! 2. a room's epoch access token, which any member holds, to post in and read the room;
//! 3. an admin key signature ([`crate::admin_auth`]), pseudonymous and per room, for admin acts.
//!
//! Tokens and signatures travel in request bodies, never in a path or a header, so no proxy log
//! holds them.

use serde::{Deserialize, Serialize};

use crate::certificate::DeviceCertificate;
use crate::join_seal::SealedFor;
use crate::log::LogEntry;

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
}

/// The limits of a relay that listed none, before mailboxes.
fn default_mailboxes() -> u32 {
    3
}

fn default_letters() -> u32 {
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
}

/// Names a relay lists in `RelayInfo::features`.
pub mod features {
    /// `POST /signals` and `StreamRecord::Signal`.
    pub const SIGNALS: &str = "signals";
    /// `POST /mailboxes`, `POST /letters` and `StreamRecord::Letter`.
    pub const MAILBOXES: &str = "mailboxes";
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomPolicy {
    /// Joins wait for an admin decision. When false, admin clients approve automatically.
    pub approval: bool,
    pub max_members: u32,
    /// Agent messages in a row before a person must speak. Members' clients apply it: an agent's
    /// client stops sending, and every client sets aside agent messages past it.
    pub agent_burst: u32,
}

impl Default for RoomPolicy {
    fn default() -> Self {
        Self { approval: true, max_members: 32, agent_burst: 40 }
    }
}

/// An admin's pseudonymous keys for one room: the Ed25519 key that signs its admin requests and
/// the HPKE key join requests are sealed to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminKey {
    #[serde(with = "crate::b64")]
    pub key: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub request_key: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRoom {
    #[serde(with = "crate::b64")]
    pub group_id: Vec<u8>,
    pub policy: RoomPolicy,
    pub admin: AdminKey,
    /// SHA-256 of the access token of epoch 0.
    #[serde(with = "crate::b64")]
    pub access_hash: Vec<u8>,
    /// A day credential presented in the creation context.
    #[serde(with = "crate::b64")]
    pub presentation: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomCreated {
    pub room_id: String,
}

/// A member's proof that it holds the room's access token for an epoch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Access {
    pub epoch: u64,
    #[serde(with = "crate::b64")]
    pub access: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomView {
    pub room_id: String,
    #[serde(with = "crate::b64")]
    pub group_id: Vec<u8>,
    pub policy: RoomPolicy,
    pub epoch: u64,
    pub last_seq: u64,
    pub member_count: u32,
    /// The room has a public listing: anyone who knows its slug can ask to join.
    pub listed: bool,
    /// Posts per device and minute the relay accepts in the room.
    pub post_limit: u32,
    pub admins: Vec<AdminKey>,
}

/// A sealed signal for the members of a room whose stream is open; the relay forwards it and
/// keeps nothing. Every id travels in the body, so no access log names the room.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostSignal {
    pub room_id: String,
    #[serde(flatten)]
    pub access: Access,
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostMessage {
    #[serde(flatten)]
    pub access: Access,
    /// Chosen by the client so a retried POST never stores the message twice.
    pub client_message_id: String,
    #[serde(with = "crate::b64")]
    pub mls_message: Vec<u8>,
    /// [`crate::access::stale_tag`]: refuses a message sealed from a stale copy of the state.
    #[serde(with = "crate::b64")]
    pub stale_tag: Vec<u8>,
    /// The minute (Unix time divided by 60) the presentations count in; the relay accepts the
    /// current minute and its neighbours, for clocks a little apart.
    pub minute: u64,
    /// Day credential presentations in the room's posting context for `minute`, one per started
    /// [`Limits::bytes_per_presentation`] of the message.
    #[serde(with = "crate::b64::list")]
    pub presentations: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Accepted {
    pub seq: u64,
    pub epoch: u64,
}

/// A room to read after a seq, with the token of the epoch to read.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadRoom {
    pub room_id: String,
    #[serde(flatten)]
    pub access: Access,
    pub after: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sync {
    pub rooms: Vec<ReadRoom>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomPage {
    pub room_id: String,
    /// Entries of the epoch read, after the seq asked, in seq order.
    pub entries: Vec<LogEntry>,
    /// The epoch's entries expired: the member can no longer catch up and asks to join again.
    #[serde(default)]
    pub gone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPage {
    pub rooms: Vec<RoomPage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteCreated {
    pub invite_id: String,
    pub token: String,
    /// `<public origin>/join/<token>`; the client appends the admins' request keys as the
    /// fragment, which no browser or client sends to the relay.
    pub url: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvitePreview {
    pub room_id: String,
    pub member_count: u32,
    pub approval: bool,
    pub expires_at: String,
    /// The admins' request keys, for a link that lost its fragment.
    #[serde(with = "crate::b64::list")]
    pub request_keys: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestJoin {
    pub sealed: Vec<SealedFor>,
    /// SHA-256 of the secret the requester follows its request with.
    #[serde(with = "crate::b64")]
    pub secret_hash: Vec<u8>,
    /// A day credential presented in the room's join context.
    #[serde(with = "crate::b64")]
    pub presentation: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinRequested {
    pub request_id: String,
    pub room_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestSecret {
    #[serde(with = "crate::b64")]
    pub secret: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestState {
    Pending,
    Approved,
    Rejected,
}

/// Where a join request stands, as its requester reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestStatus {
    pub room_id: String,
    pub state: RequestState,
    /// Once approved: the Welcome, the room policy and the first seq the new member reads.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::b64::option")]
    pub welcome: Option<Vec<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<RoomPolicy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_seq: Option<u64>,
    /// Posts per device and minute the relay accepts in the room, as at the approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_limit: Option<u32>,
}

/// A join request as the room admins fetch it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingRequest {
    pub request_id: String,
    pub sealed: Vec<SealedFor>,
    pub created_at: String,
}

/// What an admin request asks, signed inside [`crate::admin_auth::Signed`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AdminAction {
    /// Adds a requester: the commit of epoch `e`, its Welcome, and the next token's hash.
    #[serde(rename = "approve", rename_all = "camelCase")]
    Approve {
        request_id: String,
        #[serde(with = "crate::b64")]
        commit: Vec<u8>,
        #[serde(with = "crate::b64")]
        welcome: Vec<u8>,
        #[serde(with = "crate::b64")]
        next_access_hash: Vec<u8>,
    },
    #[serde(rename = "reject", rename_all = "camelCase")]
    Reject { request_id: String },
    /// Removes members; `drop_keys` are the admin keys of removed admins.
    #[serde(rename = "remove", rename_all = "camelCase")]
    Remove {
        #[serde(with = "crate::b64")]
        commit: Vec<u8>,
        #[serde(with = "crate::b64")]
        next_access_hash: Vec<u8>,
        removed: u32,
        #[serde(with = "crate::b64::list")]
        drop_keys: Vec<Vec<u8>>,
    },
    /// Changes the admin list in MLS; `drop_keys` are the admin keys of admins it demotes.
    #[serde(rename = "setAdmins", rename_all = "camelCase")]
    SetAdmins {
        #[serde(with = "crate::b64")]
        commit: Vec<u8>,
        #[serde(with = "crate::b64")]
        next_access_hash: Vec<u8>,
        #[serde(with = "crate::b64::list")]
        drop_keys: Vec<Vec<u8>>,
    },
    /// Registers the keys of an admin the MLS admin list names, as it announced them.
    #[serde(rename = "addAdminKey", rename_all = "camelCase")]
    AddAdminKey { admin: AdminKey },
    #[serde(rename = "requests")]
    Requests,
    #[serde(rename = "revokeInvite", rename_all = "camelCase")]
    RevokeInvite { invite_id: String },
    #[serde(rename = "setListing", rename_all = "camelCase")]
    SetListing(SetListing),
    #[serde(rename = "unlist")]
    Unlist,
}

/// Lists the room under a slug, or moves a slug to this room. The slug's owner key signs
/// [`crate::listing::owner_bytes`], which proves the slug's owner moves it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetListing {
    pub slug: String,
    pub title: String,
    pub description: String,
    #[serde(with = "crate::b64")]
    pub owner_key: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub owner_signature: Vec<u8>,
}

/// What anyone reads of a listed room before asking to join it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListingView {
    pub slug: String,
    pub room_id: String,
    pub title: String,
    pub description: String,
    pub member_count: u32,
    pub max_members: u32,
    #[serde(with = "crate::b64::list")]
    pub request_keys: Vec<Vec<u8>>,
}

/// A join request to follow on a stream, with the secret its requester holds.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchRequest {
    pub request_id: String,
    #[serde(with = "crate::b64")]
    pub secret: Vec<u8>,
}

/// What a stream follows: rooms from a seq with an epoch's token, and join requests.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscribe {
    #[serde(default)]
    pub rooms: Vec<ReadRoom>,
    #[serde(default)]
    pub requests: Vec<WatchRequest>,
    #[serde(default)]
    pub mailboxes: Vec<crate::mailbox::WatchMailbox>,
}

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
    /// The relay runs a newer protocol than the client: the client updates Buccanet.
    pub const UPGRADE_REQUIRED: &str = "upgrade_required";
    pub const INTERNAL: &str = "internal";
}
