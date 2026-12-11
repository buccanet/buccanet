//! The plaintext inside every MLS application message: `{v: 1, type, body}`.
//! Clients ignore types they do not know, so integrators can add their own.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::{AdminKey, DeviceKind};
use crate::devices::DevicesMessage;
use crate::handover::AdminHandover;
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
    Text(TextMessage),
    RoomMeta {
        title: String,
    },
    RoomRules(RoomRules),
    HistoryShare {
        shared_by: Author,
        title: Option<String>,
        rules: Option<RoomRules>,
        messages: Vec<SharedMessage>,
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
    Unknown {
        kind: String,
    },
}

#[derive(Serialize, Deserialize)]
struct RoomMetaBody {
    title: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryBody {
    shared_by: Author,
    title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rules: Option<RoomRules>,
    messages: Vec<SharedMessage>,
}

#[derive(Debug, thiserror::Error)]
pub enum EnvelopeError {
    #[error("envelope is not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("envelope version {0} is not supported")]
    Version(u32),
    #[error("cannot encode an unknown envelope")]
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
            _ => (true, ""),
        };
        if valid { Ok(()) } else { Err(EnvelopeError::Invalid(what)) }
    }

    /// Bounds every field a member writes, on both sides of the wire.
    fn validate(&self) -> Result<(), EnvelopeError> {
        match self {
            Envelope::Text(message) => validate_text(message),
            Envelope::Edit(_) | Envelope::Deletion(_) | Envelope::Reaction(_) | Envelope::Pin(_) => self.validate_change(),
            Envelope::RoomMeta { title } => within(title, TITLE_MAX_CHARS, "title"),
            Envelope::RoomRules(rules) => within(&rules.text, RULES_MAX_CHARS, "rules"),
            Envelope::HistoryShare { title, rules, messages, .. } => {
                within(title.as_deref().unwrap_or_default(), TITLE_MAX_CHARS, "title")?;
                within(rules.as_ref().map_or("", |rules| rules.text.as_str()), RULES_MAX_CHARS, "rules")?;
                if messages.len() > HISTORY_SHARE_MAX_MESSAGES {
                    return Err(EnvelopeError::TooLong("history share"));
                }
                messages.iter().try_for_each(|message| within(&message.text, TEXT_MAX_CHARS, "text"))
            }
            Envelope::Profiles(profiles) if profiles.len() > PROFILES_MAX => Err(EnvelopeError::TooLong("profiles")),
            Envelope::Profiles(profiles) => match profiles.iter().find(|profile| !Profile::name_fits(&profile.name)) {
                Some(_) => Err(EnvelopeError::Invalid("profile name")),
                None => Ok(()),
            },
            Envelope::Cards(cards) if cards.len() > CARDS_MAX => Err(EnvelopeError::TooLong("cards")),
            Envelope::Photo(photo) => match photo::check_image(&photo.bytes) {
                Err(photo::PhotoError::TooLarge) => Err(EnvelopeError::TooLong("photo")),
                Err(photo::PhotoError::Format) => Err(EnvelopeError::Invalid("photo")),
                Ok(()) => Ok(()),
            },
            Envelope::AdminHandover(handover) => within(&handover.device_id, 100, "device id"),
            Envelope::AdminKeys(_) | Envelope::Cards(_) | Envelope::Devices(_) | Envelope::Leaving | Envelope::Unknown { .. } => Ok(()),
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, EnvelopeError> {
        self.validate()?;
        let (kind, body) = match self {
            Envelope::Text(message) => ("text", serde_json::to_value(message)?),
            Envelope::RoomMeta { title } => ("room_meta", serde_json::to_value(RoomMetaBody { title: title.clone() })?),
            Envelope::RoomRules(rules) => ("room_rules", serde_json::to_value(rules)?),
            Envelope::HistoryShare { shared_by, title, rules, messages } => (
                "history_share",
                serde_json::to_value(HistoryBody {
                    shared_by: shared_by.clone(),
                    title: title.clone(),
                    rules: rules.clone(),
                    messages: messages.clone(),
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
            Envelope::Unknown { .. } => return Err(EnvelopeError::UnknownType),
        };
        let raw = RawEnvelope { v: ENVELOPE_VERSION, kind: kind.to_string(), body };
        Ok(serde_json::to_vec(&raw)?)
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
            "text" => Envelope::Text(serde_json::from_value(raw.body)?),
            "room_meta" => Envelope::RoomMeta { title: serde_json::from_value::<RoomMetaBody>(raw.body)?.title },
            "room_rules" => Envelope::RoomRules(serde_json::from_value(raw.body)?),
            "history_share" => {
                let body: HistoryBody = serde_json::from_value(raw.body)?;
                Envelope::HistoryShare { shared_by: body.shared_by, title: body.title, rules: body.rules, messages: body.messages }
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
            _ => Envelope::Unknown { kind: raw.kind },
        })
    }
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
    within(&message.text, TEXT_MAX_CHARS, "text")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::photo::{PHOTO_MAX_BYTES, PHOTO_PAD_BUCKET, PHOTO_PAD_RESERVE};

    fn text(text: &str, mentions: Vec<String>) -> TextMessage {
        let author = Author { name: "Ada".into(), kind: DeviceKind::Agent };
        let id = Some("Qk3x_9-aZ0bC1dE2fG3hI4".into());
        TextMessage { id, author, text: text.into(), at: "2026-11-23T00:00:00Z".into(), mentions, reply_to: None, forwarded: false }
    }

    #[test]
    fn text_round_trips_and_unknown_types_are_tolerated() {
        let text = Envelope::Text(text("hi @Bob", vec!["bob".into()]));
        assert_eq!(Envelope::decode(&text.encode().unwrap()).unwrap(), text);
        let older = br#"{"v":1,"type":"text","body":{"author":{"name":"A","kind":"human"},"text":"hi","at":"x"}}"#;
        assert!(matches!(Envelope::decode(older).unwrap(), Envelope::Text(message) if message.mentions.is_empty() && message.id.is_none()));
        let bad_id = br#"{"v":1,"type":"text","body":{"id":"x y","author":{"name":"A","kind":"human"},"text":"hi","at":"x"}}"#;
        assert!(matches!(Envelope::decode(bad_id), Err(EnvelopeError::Invalid("message id"))));
        let future = br#"{"v":1,"type":"sticker","body":{"pack":"x"}}"#;
        assert_eq!(Envelope::decode(future).unwrap(), Envelope::Unknown { kind: "sticker".into() });
        assert!(Envelope::decode(br#"{"v":2,"type":"text","body":{}}"#).is_err());
    }

    #[test]
    fn changes_to_a_message_round_trip_and_bound_their_fields() {
        let target = "Qk3x_9-aZ0bC1dE2fG3hI4".to_string();
        let edit = Envelope::Edit(Edit { target: target.clone(), text: "fixed".into(), at: "x".into(), mentions: vec![] });
        let deletion = Envelope::Deletion(Deletion { target: target.clone(), at: "x".into() });
        let reaction = Envelope::Reaction(Reaction { target: target.clone(), emoji: "👍".into() });
        let pin = Envelope::Pin(Pin { target: target.clone(), until_ms: 9 });
        for envelope in [edit, deletion, reaction, pin] {
            assert_eq!(Envelope::decode(&envelope.encode().unwrap()).unwrap(), envelope);
        }
        assert!(Envelope::Reaction(Reaction { target: target.clone(), emoji: "lol".into() }).encode().is_err());
        assert!(Envelope::Edit(Edit { target, text: " ".into(), at: "x".into(), mentions: vec![] }).encode().is_err());
        let reply = crate::mutation::ReplyTo { id: "seq-3".into(), author_name: "Bob".into(), excerpt: "Earlier".into() };
        let answer = Envelope::Text(TextMessage { reply_to: Some(reply), forwarded: true, ..text("Yes", vec![]) });
        assert_eq!(Envelope::decode(&answer.encode().unwrap()).unwrap(), answer);
    }

    #[test]
    fn rules_round_trip_alone_and_inside_a_history_share() {
        let rules = RoomRules { version: 2, text: "Only the OCR project.".into() };
        let alone = Envelope::RoomRules(rules.clone());
        assert_eq!(Envelope::decode(&alone.encode().unwrap()).unwrap(), alone);
        let author = Author { name: "Ada".into(), kind: DeviceKind::Human };
        let share = Envelope::HistoryShare { shared_by: author, title: None, rules: Some(rules), messages: vec![] };
        assert_eq!(Envelope::decode(&share.encode().unwrap()).unwrap(), share);
        let older = br#"{"v":1,"type":"history_share","body":{"sharedBy":{"name":"A","kind":"human"},"title":null,"messages":[]}}"#;
        assert!(matches!(Envelope::decode(older).unwrap(), Envelope::HistoryShare { rules: None, .. }));
    }

    #[test]
    fn profiles_round_trip_and_bound_their_names() {
        let profile = Profile { device_id: "d".into(), name: "Ada".into(), kind: DeviceKind::Agent, version: 1, signature: vec![1; 64] };
        let profiles = Envelope::Profiles(vec![profile.clone()]);
        assert_eq!(Envelope::decode(&profiles.encode().unwrap()).unwrap(), profiles);
        let unnamed = Envelope::Profiles(vec![Profile { name: " ".into(), ..profile }]);
        assert!(unnamed.encode().is_err());
        let keys = Envelope::AdminKeys(AdminKey { key: vec![1; 32], request_key: vec![2; 32] });
        assert_eq!(Envelope::decode(&keys.encode().unwrap()).unwrap(), keys);
        let sealed = crate::crypto::Sealed { kem_output: vec![5; 32], ciphertext: vec![6; 64] };
        let handover = Envelope::AdminHandover(AdminHandover { device_id: "bob".into(), sealed });
        assert_eq!(Envelope::decode(&handover.encode().unwrap()).unwrap(), handover);
        assert_eq!(Envelope::decode(&Envelope::Leaving.encode().unwrap()).unwrap(), Envelope::Leaving);
    }

    #[test]
    fn photos_round_trip_padded_and_bound_their_image() {
        let image = crate::photo::tests::png(PHOTO_MAX_BYTES);
        let photo = Envelope::Photo(Photo { device_id: "d".into(), version: 3, bytes: image, signature: vec![1; 64] });
        let encoded = photo.encode().unwrap();
        assert_eq!((encoded.len() + PHOTO_PAD_RESERVE) % PHOTO_PAD_BUCKET, 0);
        assert_eq!(Envelope::decode(&encoded).unwrap(), photo);
        let removed = Envelope::Photo(Photo { device_id: "d".into(), version: 4, bytes: vec![], signature: vec![1; 64] });
        assert_eq!(Envelope::decode(&removed.encode().unwrap()).unwrap(), removed);
        let oversized = Envelope::Photo(Photo { bytes: crate::photo::tests::png(PHOTO_MAX_BYTES + 1), ..photo_of(&removed) });
        assert!(matches!(oversized.encode(), Err(EnvelopeError::TooLong("photo"))));
        let gif = br#"{"v":1,"type":"photo","body":{"deviceId":"d","version":1,"bytes":"R0lGODlh","signature":"AQ"}}"#;
        assert!(matches!(Envelope::decode(gif), Err(EnvelopeError::Invalid("photo"))));
    }

    #[test]
    fn a_client_that_does_not_know_photos_skips_them() {
        let photo = Photo { device_id: "d".into(), version: 1, bytes: crate::photo::tests::png(40_000), signature: vec![1; 64] };
        let encoded = String::from_utf8(Envelope::Photo(photo).encode().unwrap()).unwrap();
        // An older client reads the padded envelope as a type it does not know.
        let older = encoded.replacen(r#""type":"photo""#, r#""type":"portrait""#, 1);
        assert_eq!(Envelope::decode(older.as_bytes()).unwrap(), Envelope::Unknown { kind: "portrait".into() });
    }

    fn photo_of(envelope: &Envelope) -> Photo {
        match envelope {
            Envelope::Photo(photo) => photo.clone(),
            other => panic!("expected a photo, got {other:?}"),
        }
    }

    #[test]
    fn oversized_fields_are_refused() {
        let long = Envelope::Text(text(&"x".repeat(TEXT_MAX_CHARS + 1), vec![]));
        assert!(long.encode().is_err());
        let raw = format!(r#"{{"v":1,"type":"room_meta","body":{{"title":"{}"}}}}"#, "t".repeat(TITLE_MAX_CHARS + 1));
        assert!(Envelope::decode(raw.as_bytes()).is_err());
    }
}
