//! A message as apps show it: what its author wrote, how far it got, what it answers, its
//! reactions, attachments, poll or event, and what happened to it since.

use buccanet_protocol::api::DeviceKind;
pub use buccanet_protocol::message::LinkPreview;
use buccanet_protocol::mutation::{ReplyOrigin, ReplyTo};
use serde::{Deserialize, Serialize};

pub use crate::gatherings::{EventView, PollView};
pub use crate::media::AttachmentView;
pub use crate::system::SystemEvent;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub room_id: String,
    /// Names the message in its room: the id its sender drew, or `seq-<seq>` for a text without
    /// one. Apps key their lists by it, since a message waiting in the outbox has no seq yet.
    #[serde(default)]
    pub id: String,
    /// The message's place in the room's log; 0 while it waits in the outbox.
    pub seq: u64,
    pub sender_device_id: String,
    pub author_name: String,
    pub author_kind: DeviceKind,
    pub text: String,
    pub at: String,
    /// Written by this person, from this device or another device on its roster.
    pub own: bool,
    /// Imported from a history share made by another member.
    pub shared: bool,
    /// The members the text names with `@`, by device id.
    #[serde(default)]
    pub mentions: Vec<String>,
    /// This device could not decrypt the message: `text` says so in place of its content.
    #[serde(default)]
    pub unreadable: bool,
    /// How far a message of this person got; none for the messages of others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery: Option<Delivery>,
    /// Why the relay refused a message of this person, which then waits to be retried or
    /// discarded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    /// The message this one answers, as this device knows it now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<Quote>,
    /// Forwarded from another room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forwarded: bool,
    /// When its author last edited it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edited_at: Option<String>,
    /// Deleted for everyone: `text` is empty, and apps say so in its place.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// The reactions by emoji, in the order each emoji first appeared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<ReactionCount>,
    /// Pinned for the room's members.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// Starred by this person.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starred: bool,
    /// Photos, videos, voice messages or files; `text` is then their caption.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<AttachmentView>,
    /// The text names every member; only a room admin's counts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mentions_all: bool,
    /// A poll, with its answers so far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<PollView>,
    /// An event, with its answers so far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<EventView>,
    /// What happened to the room, shown among its messages; such a message has no author.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemEvent>,
    /// When the message disappears, in milliseconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
    /// A preview of the text's first link, made by the sender's device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<LinkPreview>,
    /// The message is only emoji, this many (1 to 3), which apps show larger; 0 otherwise.
    #[serde(default)]
    pub large_emoji: u32,
    /// A person shared as a contact card; `add_shared_contact` adds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<SharedContact>,
    /// A kind of message this version does not show; `text` holds what its sender wrote for
    /// versions like this one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unsupported: bool,
}

impl Default for ChatMessage {
    fn default() -> Self {
        Self {
            room_id: String::new(),
            id: String::new(),
            seq: 0,
            sender_device_id: String::new(),
            author_name: String::new(),
            author_kind: DeviceKind::Human,
            text: String::new(),
            at: String::new(),
            own: false,
            shared: false,
            mentions: Vec::new(),
            unreadable: false,
            delivery: None,
            failure: None,
            reply_to: None,
            forwarded: false,
            edited_at: None,
            deleted: false,
            reactions: Vec::new(),
            pinned: false,
            starred: false,
            attachments: Vec::new(),
            mentions_all: false,
            poll: None,
            event: None,
            system: None,
            expires_at_ms: None,
            link_preview: None,
            large_emoji: 0,
            contact: None,
            unsupported: false,
        }
    }
}

/// What a reply shows of the message it answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    pub id: String,
    pub author_name: String,
    /// The start of its text on one line; empty when it was deleted.
    pub excerpt: String,
    /// This device holds the message, so a tap can jump to it.
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub deleted: bool,
    /// The message is this person's own, so apps say "You" in place of their name.
    #[serde(default)]
    pub own: bool,
    /// For a private reply, the room the message was posted in: apps show "Replying to
    /// <author> · <room title>", and a tap opens that room at the message while `available`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<QuoteOrigin>,
}

/// The room of the message a private reply answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuoteOrigin {
    pub room_id: String,
    /// The room's title as this device knows it, else as the replier knew it.
    #[serde(default)]
    pub room_title: Option<String>,
}

impl Quote {
    /// A quote as a reply carried it, before this device looks for the message.
    pub fn carried(reply: ReplyTo) -> Self {
        let origin = reply.origin.map(|origin| QuoteOrigin { room_id: origin.room_id, room_title: origin.room_title });
        Quote { id: reply.id, author_name: reply.author_name, excerpt: reply.excerpt, available: false, deleted: false, own: false, origin }
    }

    /// What a reply carries of this quote for the members who do not hold the message.
    pub fn reply_to(&self) -> ReplyTo {
        let origin =
            self.origin.as_ref().map(|origin| ReplyOrigin { room_id: origin.room_id.clone(), room_title: origin.room_title.clone() });
        ReplyTo { id: self.id.clone(), author_name: self.author_name.clone(), excerpt: self.excerpt.clone(), origin }
    }
}

/// How many members reacted to a message with one emoji, and whether this person is one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactionCount {
    pub emoji: String,
    pub count: u32,
    pub mine: bool,
}

/// How far a message of this person got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Delivery {
    /// Kept on this device, not taken by the relay yet.
    Pending,
    /// The relay refused it; it waits for the person.
    Failed,
    /// The relay took it.
    Sent,
    /// Every other member received it.
    Delivered,
    /// Every other member read it.
    Read,
}

impl ChatMessage {
    /// What a quote, a notification or a reaction notice shows of this message: its text, or
    /// what it holds when it has none, such as a photo or a voice message and its length.
    pub fn excerpt(&self) -> String {
        if !self.text.trim().is_empty() {
            return buccanet_protocol::mutation::excerpt(&self.text);
        }
        let held = self.attachments.first().map(crate::history::attachment_line);
        buccanet_protocol::mutation::excerpt(&held.unwrap_or_default())
    }
}

/// A person shared in a room: who it is, and its signed card, which adding the person checks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedContact {
    pub person_id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub card: buccanet_protocol::person::PersonCard,
}

impl SharedContact {
    pub fn of(card: buccanet_protocol::person::PersonCard) -> Self {
        Self { person_id: card.about.person_id.clone(), name: card.about.name.clone(), kind: card.about.kind, card }
    }
}
