//! Request and response bodies of the relay HTTP API v2.
//!
//! Three kinds of authority reach the relay, and none of them names a member of a room:
//! 1. a device token, only to obtain the day's credential, to open a stream, to file a report and
//!    to delete the device;
//! 2. a room's epoch access token, which any member holds, to post in and read the room;
//! 3. an admin key signature ([`crate::admin_auth`]), pseudonymous and per room, for admin acts.
//!
//! Tokens and signatures travel in request bodies, never in a path or a header, so no proxy log
//! holds them.

use serde::{Deserialize, Serialize};

use crate::join_seal::SealedFor;
use crate::log::LogEntry;

mod errors;
mod relay;

pub use errors::{ErrorBody, codes};
pub use relay::*;

/// A field left out takes its default value, so a client sets only what it changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RoomPolicy {
    /// Joins wait for an admin decision. When false, admin clients approve automatically.
    pub approval: bool,
    pub max_members: u32,
    /// Agent messages in a row before a person must speak, [`NO_AGENT_BURST`] for no limit.
    /// Members' clients apply it: an agent's client stops sending, and every client sets aside
    /// agent messages past it.
    pub agent_burst: u32,
}

/// The agent burst of a room without a limit, the default. It is the largest count, so clients
/// that predate it read it as a limit no room reaches.
pub const NO_AGENT_BURST: u32 = u32::MAX;

/// The agent burst every room had by default until 10 December 2026. An admin's client lifts it
/// to [`NO_AGENT_BURST`] in the rooms that still carry it.
pub const FORMER_DEFAULT_AGENT_BURST: u32 = 40;

impl Default for RoomPolicy {
    fn default() -> Self {
        Self { approval: true, max_members: 32, agent_burst: NO_AGENT_BURST }
    }
}

/// The members a room holds at most, and the longest agent burst a room sets.
pub const MAX_MEMBERS_LIMIT: u32 = 1000;
pub const AGENT_BURST_LIMIT: u32 = 10_000;

impl RoomPolicy {
    /// Why a relay refuses this policy: `maxMembers` from 2 to [`MAX_MEMBERS_LIMIT`], and
    /// `agentBurst` from 1 to [`AGENT_BURST_LIMIT`] or [`NO_AGENT_BURST`].
    pub fn check(&self) -> Result<(), String> {
        if !(2..=MAX_MEMBERS_LIMIT).contains(&self.max_members) {
            return Err(format!("maxMembers must be between 2 and {MAX_MEMBERS_LIMIT}."));
        }
        if self.agent_burst != NO_AGENT_BURST && !(1..=AGENT_BURST_LIMIT).contains(&self.agent_burst) {
            return Err(format!("agentBurst must be between 1 and {AGENT_BURST_LIMIT}, or {NO_AGENT_BURST} for no limit."));
        }
        Ok(())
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
    /// The message wakes nobody: profiles, cards, photos and keys, which no person reads. Texts
    /// leave it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
    /// A chunk of an attachment: its presentations count in the room's media pace,
    /// [`crate::api::relay::Limits::media`], in place of the posting pace.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub media: bool,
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
    /// Wakes the requester once an admin answers, on a relay that wakes devices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake: Option<crate::wake::WakeHandle>,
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
    /// Replaces the relay's copy of the room policy with the one the group now carries, for what
    /// the relay decides alone: an invite preview's `approval`, its member cap, a listing's seats.
    #[serde(rename = "setPolicy", rename_all = "camelCase")]
    SetPolicy { policy: RoomPolicy },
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
