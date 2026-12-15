//! Buccanet client SDK.
//!
//! One `Client` is one device: it owns its MLS state, talks to a relay, and turns
//! the logs of its rooms into [`ClientEvent`]s. The host persists the opaque state blob
//! it receives through [`ClientHost::save_state`] and hands it back to [`Client::restore`].

mod acting;
mod activity;
mod admins;
mod arrival;
mod browsing;
mod change_queue;
mod changes;
mod client;
mod cold;
mod commits;
mod composing;
mod contacts;
mod deletion;
mod delivery;
mod devices;
mod direct;
mod disappearing;
mod drafts;
mod emoji;
mod envelopes;
mod error;
mod events;
mod gallery;
mod gatherings;
mod groups;
mod handles;
mod handover;
mod history;
pub mod invisible;
mod invite_links;
mod invites;
mod joining;
mod listings;
mod live;
mod mailbox;
mod marks;
mod media;
mod media_receive;
pub mod media_store;
mod mentions;
mod message_view;
mod messaging;
mod mls;
mod notifying;
mod organizing;
mod outbox;
mod persons;
mod photo_sharing;
mod photos;
mod prefs;
mod presence;
mod privacy;
mod private_replies;
mod processing;
mod profiles;
mod reading;
mod relay;
mod reports;
mod requests;
mod room_details;
mod room_info;
mod room_messages;
mod room_policy;
mod room_state;
mod rooms;
mod rules;
mod safety;
mod search;
pub mod secrets;
mod signals;
mod sse;
mod state;
mod streaming;
mod sync;
mod system;
mod time;
mod trust;
mod wakes;
mod wallet;

pub use acting::{MessageActions, ReactionDetail, Receipt};
pub use browsing::MessagePage;
pub use buccanet_protocol::api::codes::{INVITE_EXPIRED as INVITE_EXPIRED_CODE, NOT_FOUND as NOT_FOUND_CODE};
pub use buccanet_protocol::api::{AGENT_BURST_LIMIT, DeviceKind, ListingView, MAX_MEMBERS_LIMIT, NO_AGENT_BURST, RoomPolicy};
pub use buccanet_protocol::envelope::{RoomRules, TEXT_MAX_CHARS};
pub use buccanet_protocol::gathering::{EventInfo, RsvpAnswer};
pub use buccanet_protocol::media::{ATTACHMENT_MAX_BYTES, AttachmentKind};
pub use buccanet_protocol::message::LinkPreview;
pub use buccanet_protocol::report::ReportReason;
pub use buccanet_protocol::wake::{NotificationLevel, Platform};
pub use client::{Client, ClientHost, JoinPending};
pub use composing::Compose;
pub use devices::device_code;
pub use emoji::emoji_only;
pub use error::{
    ADMIN_PENDING_CODE, ALREADY_MEMBER_CODE, ATTACHMENT_TOO_LARGE_CODE, LAST_ADMIN_CODE, NETWORK_CODE, RELAY_UNAVAILABLE_CODE,
    SUCCESSOR_NOT_READY_CODE, SdkError,
};
pub use events::{
    Activity, ChatMessage, ClientEvent, Contact, Delivery, DeviceInfo, Invitation, MemberInfo, PendingJoin, Presence, Quote, QuoteOrigin,
    ReactionCount, RoomInfo, SharedContact,
};
pub use gallery::SharedKind;
pub use gatherings::{EventView, PollOption, PollView};
pub use groups::GroupDraft;
pub use handles::Handle;
pub use invite_links::InviteLinkInfo;
pub use invites::{agent_join_command, invite_message};
pub use joining::RoomPreview;
pub use media::{AttachmentDraft, AttachmentView, TransferState};
pub use mentions::mentioned;
pub use notifying::NotificationDefaults;
pub use organizing::ChatList;
pub use privacy::{Audience, Privacy};
pub use private_replies::PrivateReply;
pub use relay::{check_invite_relay, check_relay_url};
pub use reports::Report;
pub use room_details::SettingsEdit;
pub use rules::default_rules;
pub use search::{SearchHit, SearchResults, TextRange};
pub use state::Owner;
pub use system::SystemEvent;
