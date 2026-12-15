//! Messages as foreign languages see them, with their delivery, quote, reactions, pin and star,
//! and the pages of history apps read. Conversions go both ways, since apps hand a message back
//! to ask whether it notifies.

use buccanet_sdk as sdk;

use crate::gatherings::{EventView, PollView};
use crate::media::AttachmentView;
use crate::system::SystemEvent;
use crate::types::DeviceKind;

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
    /// The message this one answers.
    pub reply_to: Option<Quote>,
    pub forwarded: bool,
    /// When its author last edited it.
    pub edited_at: Option<String>,
    /// Deleted for everyone: `text` is empty, and apps say so in its place.
    pub deleted: bool,
    /// The reactions by emoji, in the order each emoji first appeared.
    pub reactions: Vec<ReactionCount>,
    pub pinned: bool,
    pub starred: bool,
    /// Photos, videos, voice messages or files; `text` is then their caption.
    pub attachments: Vec<AttachmentView>,
    /// The text names every member.
    pub mentions_all: bool,
    pub poll: Option<PollView>,
    pub event: Option<EventView>,
    /// What happened to the room; such a message has no author.
    pub system: Option<SystemEvent>,
    /// When the message disappears, in milliseconds since the epoch.
    pub expires_at_ms: Option<u64>,
    /// A preview of the text's first link, made by the sender's device.
    pub link_preview: Option<LinkPreview>,
    /// The message is only emoji, this many (1 to 3), which apps show larger; 0 otherwise.
    pub large_emoji: u32,
    /// A person shared as a contact card; `add_shared_contact` adds it.
    pub contact: Option<crate::people::SharedContact>,
    /// A kind of message this version does not show; `text` holds its fallback.
    pub unsupported: bool,
}

/// What a link shows before anyone opens it; the thumbnail is a JPEG, PNG or WebP of 8 KB at most.
#[derive(Debug, Clone, uniffi::Record)]
pub struct LinkPreview {
    pub url: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub thumbnail: Vec<u8>,
}

impl From<sdk::LinkPreview> for LinkPreview {
    fn from(p: sdk::LinkPreview) -> Self {
        Self { url: p.url, title: p.title, description: p.description, thumbnail: p.thumbnail }
    }
}

impl From<LinkPreview> for sdk::LinkPreview {
    fn from(p: LinkPreview) -> Self {
        Self { url: p.url, title: p.title, description: p.description, thumbnail: p.thumbnail }
    }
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

/// What a reply shows of the message it answers.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Quote {
    pub id: String,
    pub author_name: String,
    pub excerpt: String,
    /// This device holds the message, so a tap can jump to it.
    pub available: bool,
    pub deleted: bool,
    /// The message is this person's own, so apps say "You" in place of their name.
    pub own: bool,
    /// For a private reply, the room the message was posted in: show "Replying to <author> ·
    /// <room title>", and open that room at the message on a tap while `available`.
    pub origin: Option<QuoteOrigin>,
}

/// The room of the message a private reply answers.
#[derive(Debug, Clone, uniffi::Record)]
pub struct QuoteOrigin {
    pub room_id: String,
    pub room_title: Option<String>,
}

/// How many members reacted with one emoji, and whether this person is one.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ReactionCount {
    pub emoji: String,
    pub count: u32,
    pub mine: bool,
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

impl From<sdk::Quote> for Quote {
    fn from(q: sdk::Quote) -> Self {
        let origin = q.origin.map(|o| QuoteOrigin { room_id: o.room_id, room_title: o.room_title });
        Self { id: q.id, author_name: q.author_name, excerpt: q.excerpt, available: q.available, deleted: q.deleted, own: q.own, origin }
    }
}

impl From<Quote> for sdk::Quote {
    fn from(q: Quote) -> Self {
        let origin = q.origin.map(|o| sdk::QuoteOrigin { room_id: o.room_id, room_title: o.room_title });
        Self { id: q.id, author_name: q.author_name, excerpt: q.excerpt, available: q.available, deleted: q.deleted, own: q.own, origin }
    }
}

impl From<sdk::ReactionCount> for ReactionCount {
    fn from(r: sdk::ReactionCount) -> Self {
        Self { emoji: r.emoji, count: r.count, mine: r.mine }
    }
}

impl From<ReactionCount> for sdk::ReactionCount {
    fn from(r: ReactionCount) -> Self {
        Self { emoji: r.emoji, count: r.count, mine: r.mine }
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
            reply_to: m.reply_to.map(Into::into),
            forwarded: m.forwarded,
            edited_at: m.edited_at,
            deleted: m.deleted,
            reactions: m.reactions.into_iter().map(Into::into).collect(),
            pinned: m.pinned,
            starred: m.starred,
            attachments: m.attachments.into_iter().map(Into::into).collect(),
            mentions_all: m.mentions_all,
            poll: m.poll.map(Into::into),
            event: m.event.map(Into::into),
            system: m.system.map(Into::into),
            expires_at_ms: m.expires_at_ms,
            link_preview: m.link_preview.map(Into::into),
            large_emoji: m.large_emoji,
            contact: m.contact.map(Into::into),
            unsupported: m.unsupported,
        }
    }
}

/// A message an app hands back, as to ask whether it notifies.
impl From<ChatMessage> for sdk::ChatMessage {
    fn from(m: ChatMessage) -> Self {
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
            reply_to: m.reply_to.map(Into::into),
            forwarded: m.forwarded,
            edited_at: m.edited_at,
            deleted: m.deleted,
            reactions: m.reactions.into_iter().map(Into::into).collect(),
            pinned: m.pinned,
            starred: m.starred,
            attachments: m.attachments.into_iter().map(Into::into).collect(),
            mentions_all: m.mentions_all,
            poll: m.poll.map(Into::into),
            event: m.event.map(Into::into),
            system: m.system.map(Into::into),
            expires_at_ms: m.expires_at_ms,
            link_preview: m.link_preview.map(Into::into),
            large_emoji: m.large_emoji,
            // The card stays with the core: an app hands a message back only to ask about it.
            contact: None,
            unsupported: m.unsupported,
        }
    }
}
