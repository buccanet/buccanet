//! The plaintext inside every MLS application message: `{v: 1, type, body}`.
//! Clients ignore types they do not know, so integrators can add their own.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::{AdminKey, DeviceKind};
use crate::devices::DevicesMessage;
use crate::gathering::{EventUpdate, PollClose, Rsvp, Vote};
use crate::handover::AdminHandover;
use crate::media::{ATTACHMENTS_MAX, Chunk};
use crate::message::{TextMessage, is_message_id};
use crate::mutation::{Deletion, Edit, Pin, Reaction, check_target, is_reaction};
use crate::person::PersonCard;
use crate::photo::{self, Photo};
use crate::profile::{PROFILES_MAX, Profile};

pub const ENVELOPE_VERSION: u32 = 1;
/// Upper bound of a serialized history share, so it always fits a relay request.
pub const HISTORY_SHARE_MAX_BYTES: usize = 64 * 1024;
pub const HISTORY_SHARE_MAX_MESSAGES: usize = 50;
/// Longest text a message carries, in characters.
pub const TEXT_MAX_CHARS: usize = 16_000;
/// Longest room title, in characters.
pub const TITLE_MAX_CHARS: usize = 100;
/// Longest room description, in characters.
pub const DESCRIPTION_MAX_CHARS: usize = 500;
/// Longest room rules, in characters.
pub const RULES_MAX_CHARS: usize = 8_000;
/// Most members a text names, as many as a room holds.
pub const MENTIONS_MAX: usize = 1000;
/// Person cards per envelope: a card with a few devices is one or two kilobytes.
pub const CARDS_MAX: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawEnvelope {
    pub v: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub body: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Author {
    pub name: String,
    pub kind: DeviceKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedMessage {
    /// The message's id in the room, so a reply or reaction to it still finds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub seq: u64,
    pub sender_device_id: String,
    pub author: Author,
    pub text: String,
    pub at: String,
    /// The message it answers, as the text carried it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<crate::mutation::ReplyTo>,
}

/// What the room admin asks of every member, people and agents alike. A higher version
/// replaces a lower one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomRules {
    pub version: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Envelope {
    Text(Box<TextMessage>),
    /// The room's title, and its description when an admin wrote one.
    RoomMeta {
        title: String,
        description: Option<String>,
    },
    /// The room's photo, from an admin; empty bytes remove it.
    RoomPhoto {
        bytes: Vec<u8>,
    },
    RoomRules(RoomRules),
    HistoryShare {
        shared_by: Author,
        title: Option<String>,
        rules: Option<RoomRules>,
        messages: Vec<SharedMessage>,
        /// The room's description and photo, which a member joining later has no other way to
        /// learn: what admins set before it joined is sealed for the members of that time.
        description: Option<String>,
        photo: Vec<u8>,
    },
    /// Signed member profiles: a member's own on joining and on each rename, and every
    /// member's from the admin who lets someone in.
    Profiles(Vec<Profile>),
    /// An admin's pseudonymous keys for the room, announced to the other admins, who register
    /// them with the relay. Counts only from a member the MLS admin list names.
    AdminKeys(AdminKey),
    /// A fresh admin key sealed to the member a leaving admin hands the role to (`handover.rs`).
    /// Older clients skip it as unknown.
    AdminHandover(AdminHandover),
    /// Person cards: a member's own, and every member's from the admin who lets someone in, so
    /// members know which devices belong to one person and how to invite it.
    Cards(Vec<PersonCard>),
    /// A member's photo, signed by its device: a member's own on each change and on joining, and
    /// every member's from the admin who lets someone in. Older clients skip it as unknown.
    Photo(Photo),
    /// Between the devices of one person, in their private room only (`devices.rs`).
    Devices(DevicesMessage),
    /// The sender left the room; an admin removes its leaf with a commit.
    Leaving,
    /// A message's new text, from its author's person (`mutation.rs`).
    Edit(Edit),
    /// A message deleted for every member, by its author's person or a room admin.
    Deletion(Deletion),
    /// A member's reaction to a message, or its removal.
    Reaction(Reaction),
    /// A message pinned or unpinned for every member.
    Pin(Pin),
    /// A piece of an attachment's bytes, from the member that sent the attachment (`media.rs`).
    Chunk(Chunk),
    /// A member's answer to a poll, and the poll closed by its author (`gathering.rs`).
    Vote(Vote),
    PollClose(PollClose),
    /// A member's answer to an event, and the event changed by its author.
    Rsvp(Rsvp),
    EventUpdate(EventUpdate),
    /// A type this client does not know; `fallback` is the `fallbackText` its sender wrote for
    /// clients like this one, shown in its place.
    Unknown {
        kind: String,
        fallback: Option<String>,
    },
}

#[derive(Serialize, Deserialize)]
struct RoomMetaBody {
    title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct RoomPhotoBody {
    #[serde(with = "crate::b64")]
    bytes: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryBody {
    shared_by: Author,
    title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rules: Option<RoomRules>,
    messages: Vec<SharedMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    photo: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum EnvelopeError {
    #[error("envelope is not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("envelope version {0} is not supported")]
    Version(u32),
    #[error("an unknown envelope cannot take a type this version knows")]
    UnknownType,
    #[error("{0} is too long")]
    TooLong(&'static str),
    #[error("{0} is not valid")]
    Invalid(&'static str),
}

fn within(text: &str, max_chars: usize, what: &'static str) -> Result<(), EnvelopeError> {
    if text.chars().count() > max_chars {
        return Err(EnvelopeError::TooLong(what));
    }
    Ok(())
}

impl Envelope {
    /// True for what a person reads, a text, which wakes the room's closed apps. Profiles, cards,
    /// photos, keys, rules and history travel quietly.
    pub fn wakes(&self) -> bool {
        matches!(self, Envelope::Text(_))
    }

    /// Checks a change to a message: its target and what it carries.
    fn validate_change(&self) -> Result<(), EnvelopeError> {
        let (valid, what) = match self {
            Envelope::Edit(edit) => (edit.valid(), "edit"),
            Envelope::Deletion(deletion) => (check_target(&deletion.target), "deletion"),
            Envelope::Reaction(reaction) => (check_target(&reaction.target) && is_reaction(&reaction.emoji), "reaction"),
            Envelope::Pin(pin) => (check_target(&pin.target), "pin"),
            Envelope::Chunk(chunk) => (chunk.valid(), "chunk"),
            Envelope::Vote(vote) => (vote.valid(), "vote"),
            Envelope::PollClose(close) => (check_target(&close.target), "poll close"),
            Envelope::Rsvp(rsvp) => (check_target(&rsvp.target), "rsvp"),
            Envelope::EventUpdate(update) => (check_target(&update.target) && update.event.valid(), "event update"),
            _ => (true, ""),
        };
        if valid { Ok(()) } else { Err(EnvelopeError::Invalid(what)) }
    }

    /// Bounds every field a member writes, on both sides of the wire.
    fn validate(&self) -> Result<(), EnvelopeError> {
        match self {
            Envelope::Text(message) => validate_text(message),
            Envelope::Edit(_)
            | Envelope::Deletion(_)
            | Envelope::Reaction(_)
            | Envelope::Pin(_)
            | Envelope::Chunk(_)
            | Envelope::Vote(_)
            | Envelope::PollClose(_)
            | Envelope::Rsvp(_)
            | Envelope::EventUpdate(_) => self.validate_change(),
            Envelope::RoomMeta { title, description } => {
                within(title, TITLE_MAX_CHARS, "title")?;
                within(description.as_deref().unwrap_or_default(), DESCRIPTION_MAX_CHARS, "description")
            }
            Envelope::RoomPhoto { bytes } => check_photo(bytes),
            Envelope::RoomRules(rules) => within(&rules.text, RULES_MAX_CHARS, "rules"),
            Envelope::HistoryShare { title, rules, messages, description, photo, .. } => {
                within(title.as_deref().unwrap_or_default(), TITLE_MAX_CHARS, "title")?;
                within(description.as_deref().unwrap_or_default(), DESCRIPTION_MAX_CHARS, "description")?;
                if photo::check_image(photo).is_err() {
                    return Err(EnvelopeError::Invalid("photo"));
                }
                within(rules.as_ref().map_or("", |rules| rules.text.as_str()), RULES_MAX_CHARS, "rules")?;
                validate_shared(messages)
            }
            Envelope::Profiles(profiles) if profiles.len() > PROFILES_MAX => Err(EnvelopeError::TooLong("profiles")),
            Envelope::Profiles(profiles) => match profiles.iter().find(|profile| !Profile::name_fits(&profile.name)) {
                Some(_) => Err(EnvelopeError::Invalid("profile name")),
                None => Ok(()),
            },
            Envelope::Cards(cards) if cards.len() > CARDS_MAX => Err(EnvelopeError::TooLong("cards")),
            Envelope::Photo(photo) => check_photo(&photo.bytes),
            Envelope::AdminHandover(handover) => within(&handover.device_id, 100, "device id"),
            Envelope::AdminKeys(_) | Envelope::Cards(_) | Envelope::Devices(_) | Envelope::Leaving | Envelope::Unknown { .. } => Ok(()),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, EnvelopeError> {
        self.validate()?;
        let (kind, body) = match self {
            Envelope::Text(message) => ("text", serde_json::to_value(message)?),
            Envelope::RoomMeta { title, description } => {
                ("room_meta", serde_json::to_value(RoomMetaBody { title: title.clone(), description: description.clone() })?)
            }
            Envelope::RoomPhoto { bytes } => {
                return Self::encode_padded("room_photo", serde_json::to_value(RoomPhotoBody { bytes: bytes.clone() })?);
            }
            Envelope::RoomRules(rules) => ("room_rules", serde_json::to_value(rules)?),
            Envelope::HistoryShare { shared_by, title, rules, messages, description, photo } => (
                "history_share",
                serde_json::to_value(HistoryBody {
                    shared_by: shared_by.clone(),
                    title: title.clone(),
                    rules: rules.clone(),
                    messages: messages.clone(),
                    description: description.clone(),
                    photo: photo.clone(),
                })?,
            ),
            Envelope::Profiles(profiles) => ("profiles", serde_json::to_value(profiles)?),
            Envelope::AdminKeys(keys) => ("admin_keys", serde_json::to_value(keys)?),
            Envelope::AdminHandover(handover) => ("admin_handover", serde_json::to_value(handover)?),
            Envelope::Cards(cards) => ("cards", serde_json::to_value(cards)?),
            Envelope::Devices(message) => ("devices", serde_json::to_value(message)?),
            Envelope::Photo(photo) => return Self::encode_padded("photo", serde_json::to_value(photo)?),
            Envelope::Leaving => ("leaving", serde_json::json!({})),
            Envelope::Edit(edit) => ("edit", serde_json::to_value(edit)?),
            Envelope::Deletion(deletion) => ("deletion", serde_json::to_value(deletion)?),
            Envelope::Reaction(reaction) => ("reaction", serde_json::to_value(reaction)?),
            Envelope::Pin(pin) => ("pin", serde_json::to_value(pin)?),
            Envelope::Chunk(chunk) => ("chunk", serde_json::to_value(chunk)?),
            Envelope::Vote(vote) => ("vote", serde_json::to_value(vote)?),
            Envelope::PollClose(close) => ("poll_close", serde_json::to_value(close)?),
            Envelope::Rsvp(rsvp) => ("rsvp", serde_json::to_value(rsvp)?),
            Envelope::EventUpdate(update) => ("event_update", serde_json::to_value(update)?),
            Envelope::Unknown { kind, fallback } => return Self::encode_unknown(kind, fallback.as_deref()),
        };
        let raw = RawEnvelope { v: ENVELOPE_VERSION, kind: kind.to_string(), body };
        Ok(serde_json::to_vec(&raw)?)
    }

    /// An envelope of a type a later client may define, with the text older clients show in its
    /// place. Tests send one to see how clients show what they cannot read; a type this version
    /// knows is refused, since it would decode as that type.
    fn encode_unknown(kind: &str, fallback: Option<&str>) -> Result<Vec<u8>, EnvelopeError> {
        let body = match fallback {
            Some(text) => serde_json::json!({ "fallbackText": text }),
            None => serde_json::json!({}),
        };
        let bytes = serde_json::to_vec(&RawEnvelope { v: ENVELOPE_VERSION, kind: kind.to_string(), body })?;
        match Self::decode(&bytes) {
            Ok(Envelope::Unknown { kind: decoded, .. }) if decoded == kind => Ok(bytes),
            _ => Err(EnvelopeError::UnknownType),
        }
    }

    /// A photo envelope, padded with JSON whitespace to its size bucket: decoders, older ones
    /// included, skip whitespace after the value.
    fn encode_padded(kind: &str, body: Value) -> Result<Vec<u8>, EnvelopeError> {
        let raw = RawEnvelope { v: ENVELOPE_VERSION, kind: kind.to_string(), body };
        let mut bytes = serde_json::to_vec(&raw)?;
        bytes.resize(photo::padded_len(bytes.len()), b' ');
        Ok(bytes)
    }

    pub fn decode(bytes: &[u8]) -> Result<Envelope, EnvelopeError> {
        let raw: RawEnvelope = serde_json::from_slice(bytes)?;
        if raw.v != ENVELOPE_VERSION {
            return Err(EnvelopeError::Version(raw.v));
        }
        let envelope = Self::from_raw(raw)?;
        envelope.validate()?;
        Ok(envelope)
    }

    fn from_raw(raw: RawEnvelope) -> Result<Envelope, EnvelopeError> {
        Ok(match raw.kind.as_str() {
            "text" => Envelope::Text(Box::new(serde_json::from_value(raw.body)?)),
            "room_meta" => {
                let body: RoomMetaBody = serde_json::from_value(raw.body)?;
                Envelope::RoomMeta { title: body.title, description: body.description }
            }
            "room_photo" => Envelope::RoomPhoto { bytes: serde_json::from_value::<RoomPhotoBody>(raw.body)?.bytes },
            "room_rules" => Envelope::RoomRules(serde_json::from_value(raw.body)?),
            "history_share" => {
                let body: HistoryBody = serde_json::from_value(raw.body)?;
                Envelope::HistoryShare {
                    shared_by: body.shared_by,
                    title: body.title,
                    rules: body.rules,
                    messages: body.messages,
                    description: body.description,
                    photo: body.photo,
                }
            }
            "profiles" => Envelope::Profiles(serde_json::from_value(raw.body)?),
            "admin_keys" => Envelope::AdminKeys(serde_json::from_value(raw.body)?),
            "admin_handover" => Envelope::AdminHandover(serde_json::from_value(raw.body)?),
            "cards" => Envelope::Cards(serde_json::from_value(raw.body)?),
            "devices" => Envelope::Devices(serde_json::from_value(raw.body)?),
            "photo" => Envelope::Photo(serde_json::from_value(raw.body)?),
            "leaving" => Envelope::Leaving,
            "edit" => Envelope::Edit(serde_json::from_value(raw.body)?),
            "deletion" => Envelope::Deletion(serde_json::from_value(raw.body)?),
            "reaction" => Envelope::Reaction(serde_json::from_value(raw.body)?),
            "pin" => Envelope::Pin(serde_json::from_value(raw.body)?),
            "chunk" => Envelope::Chunk(serde_json::from_value(raw.body)?),
            "vote" => Envelope::Vote(serde_json::from_value(raw.body)?),
            "poll_close" => Envelope::PollClose(serde_json::from_value(raw.body)?),
            "rsvp" => Envelope::Rsvp(serde_json::from_value(raw.body)?),
            "event_update" => Envelope::EventUpdate(serde_json::from_value(raw.body)?),
            _ => {
                let fallback = raw.body.get("fallbackText").and_then(Value::as_str).map(|text| text.chars().take(TEXT_MAX_CHARS).collect());
                Envelope::Unknown { kind: raw.kind, fallback }
            }
        })
    }
}

/// Bounds a photo's image: an envelope error for one too large or of another format.
fn check_photo(bytes: &[u8]) -> Result<(), EnvelopeError> {
    match photo::check_image(bytes) {
        Err(photo::PhotoError::TooLarge) => Err(EnvelopeError::TooLong("photo")),
        Err(photo::PhotoError::Format) => Err(EnvelopeError::Invalid("photo")),
        Ok(()) => Ok(()),
    }
}

/// Bounds the messages of a history share: their count, texts and replies.
fn validate_shared(messages: &[SharedMessage]) -> Result<(), EnvelopeError> {
    if messages.len() > HISTORY_SHARE_MAX_MESSAGES {
        return Err(EnvelopeError::TooLong("history share"));
    }
    if messages.iter().any(|message| message.reply_to.as_ref().is_some_and(|reply| !reply.valid())) {
        return Err(EnvelopeError::Invalid("reply"));
    }
    messages.iter().try_for_each(|message| within(&message.text, TEXT_MAX_CHARS, "text"))
}

/// Bounds a text's mentions, id, reply and length.
fn validate_text(message: &TextMessage) -> Result<(), EnvelopeError> {
    if message.mentions.len() > MENTIONS_MAX {
        return Err(EnvelopeError::TooLong("mentions"));
    }
    if message.id.as_deref().is_some_and(|id| !is_message_id(id)) {
        return Err(EnvelopeError::Invalid("message id"));
    }
    if message.reply_to.as_ref().is_some_and(|reply| !reply.valid()) {
        return Err(EnvelopeError::Invalid("reply"));
    }
    if message.attachments.len() > ATTACHMENTS_MAX {
        return Err(EnvelopeError::TooLong("attachments"));
    }
    if message.attachments.iter().any(|attachment| !attachment.valid()) {
        return Err(EnvelopeError::Invalid("attachment"));
    }
    if message.link_preview.as_ref().is_some_and(|preview| !preview.valid()) {
        return Err(EnvelopeError::Invalid("link preview"));
    }
    if message.poll.as_ref().is_some_and(|poll| !poll.valid()) || message.event.as_ref().is_some_and(|event| !event.valid()) {
        return Err(EnvelopeError::Invalid("poll or event"));
    }
    within(&message.text, TEXT_MAX_CHARS, "text")
}

#[cfg(test)]
#[path = "envelope_tests.rs"]
mod tests;
