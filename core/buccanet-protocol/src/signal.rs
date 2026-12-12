//! Signals: typing, read positions and presence. They travel sealed under a key every member of an
//! epoch exports from the MLS group (`SIGNALS_LABEL`), go only to the members whose stream is open,
//! and are never stored. They are not MLS messages, so sending one moves no ratchet and changes
//! no state a device keeps. The sender signs each signal with its MLS leaf key, and receivers
//! check it against the group's tree.
//!
//! A receiver checks the signature over the content as it decoded it, so a field it does not know
//! breaks the check. A new piece of information therefore travels as a body of its own, which older
//! clients drop as an unknown type, and the bodies they know keep their fields.

use serde::{Deserialize, Serialize};

use crate::crypto::{self, CryptoError};

/// MLS exporter label of the epoch's signal key.
pub const SIGNALS_LABEL: &str = "buccanet signals";
/// The largest sealed signal a relay forwards.
pub const SEALED_SIGNAL_MAX: usize = 1024;
const SIGNATURE_LABEL: &[u8] = b"buccanet signal v1\0";
/// The longest step an agent shows, in characters.
pub const STEP_MAX_CHARS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PresenceState {
    Online,
    Away,
    /// An agent at work on what the room asked.
    Working,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SignalBody {
    Typing {
        active: bool,
    },
    /// Recording a voice message, which members see apart from typing. A body of its own, so
    /// versions without it drop it.
    Recording {
        active: bool,
    },
    /// The last seq of the room's log the sender has read.
    Read {
        seq: u64,
    },
    /// The last seq of the room's log the sender has received, read or not. Senders show a
    /// message delivered once every other member received it.
    Received {
        seq: u64,
    },
    /// Repeats the sender's read position, so a member coming online learns it.
    #[serde(rename_all = "camelCase")]
    Presence {
        state: PresenceState,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        read_seq: Option<u64>,
    },
    /// What an agent working in the room does now, such as `Drafting release notes`; none when it
    /// works without saying. It goes with each heartbeat that says working, and counts only while
    /// the sender shows working.
    Step {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

/// A step as it travels: on one line, with single spaces, trimmed, and of 1 to `STEP_MAX_CHARS`
/// characters. None for one that is empty or too long once so written.
pub fn step_text(raw: &str) -> Option<String> {
    let text = raw.split(|c: char| c.is_whitespace() || c.is_control()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    (!text.is_empty() && text.chars().count() <= STEP_MAX_CHARS).then_some(text)
}

/// What the sender signs: the room and epoch bind the signal to one group, the counter rises
/// with each signal of a device in an epoch, so receivers refuse a replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignalContent {
    pub device_id: String,
    pub counter: u64,
    pub at_ms: u64,
    pub body: SignalBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Signal {
    #[serde(flatten)]
    pub content: SignalContent,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SignalError {
    #[error("the signal does not open with this epoch's key")]
    Open,
    #[error("the signal is not valid: {0}")]
    Invalid(String),
    #[error("the sealed signal is larger than {SEALED_SIGNAL_MAX} bytes")]
    TooLarge,
    #[error(transparent)]
    Crypto(#[from] CryptoError),
}

impl SignalContent {
    pub fn signed_bytes(&self, room_id: &str, epoch: u64) -> Vec<u8> {
        let content = serde_json::to_vec(self).expect("a signal always serializes");
        [SIGNATURE_LABEL, &associated_data(room_id, epoch), &content].concat()
    }
}

impl Signal {
    /// Checks the signature against the sender's leaf key.
    pub fn check(&self, room_id: &str, epoch: u64, public_key: &[u8]) -> Result<(), CryptoError> {
        crypto::verify(public_key, &self.content.signed_bytes(room_id, epoch), &self.signature)
    }
}

/// Binds a sealed signal to its room and epoch.
fn associated_data(room_id: &str, epoch: u64) -> Vec<u8> {
    [room_id.as_bytes(), &[0], &epoch.to_be_bytes()].concat()
}

pub fn seal(key: &[u8], room_id: &str, epoch: u64, signal: &Signal) -> Result<Vec<u8>, SignalError> {
    let plaintext = serde_json::to_vec(signal).map_err(|error| SignalError::Invalid(error.to_string()))?;
    let sealed = crypto::aead_seal(key, &associated_data(room_id, epoch), &plaintext)?;
    if sealed.len() > SEALED_SIGNAL_MAX {
        return Err(SignalError::TooLarge);
    }
    Ok(sealed)
}

pub fn open(key: &[u8], room_id: &str, epoch: u64, sealed: &[u8]) -> Result<Signal, SignalError> {
    let plaintext = crypto::aead_open(key, &associated_data(room_id, epoch), sealed).map_err(|_| SignalError::Open)?;
    serde_json::from_slice(&plaintext).map_err(|error| SignalError::Invalid(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{AEAD_KEY_BYTES, new_signing_key, random, sign};

    fn signed(private: &[u8], body: SignalBody) -> Signal {
        let content = SignalContent { device_id: "ada".into(), counter: 3, at_ms: 1_000, body };
        let signature = sign(private, &content.signed_bytes("room", 4)).unwrap();
        Signal { content, signature }
    }

    #[test]
    fn a_signal_opens_and_checks_in_its_room_and_epoch_only() {
        let (private, public) = new_signing_key().unwrap();
        let key = random(AEAD_KEY_BYTES).unwrap();
        let signal = signed(&private, SignalBody::Presence { state: PresenceState::Working, read_seq: Some(9) });
        let sealed = seal(&key, "room", 4, &signal).unwrap();
        let opened = open(&key, "room", 4, &sealed).unwrap();
        assert_eq!(opened, signal);
        assert!(opened.check("room", 4, &public).is_ok());
        assert!(opened.check("room", 5, &public).is_err());
        assert_eq!(open(&key, "room", 5, &sealed), Err(SignalError::Open));
        assert_eq!(open(&key, "other", 4, &sealed), Err(SignalError::Open));
        let (_, stranger) = new_signing_key().unwrap();
        assert!(opened.check("room", 4, &stranger).is_err());
    }

    #[test]
    fn a_changed_body_breaks_the_signature() {
        let (private, public) = new_signing_key().unwrap();
        let mut signal = signed(&private, SignalBody::Typing { active: true });
        signal.content.body = SignalBody::Typing { active: false };
        assert!(signal.check("room", 4, &public).is_err());
    }

    #[test]
    fn bodies_have_a_stable_form_and_unknown_kinds_decode() {
        let body = serde_json::to_string(&SignalBody::Presence { state: PresenceState::Online, read_seq: None }).unwrap();
        assert_eq!(body, r#"{"type":"presence","state":"online"}"#);
        let read: SignalBody = serde_json::from_str(r#"{"type":"read","seq":12}"#).unwrap();
        assert_eq!(read, SignalBody::Read { seq: 12 });
        let later: SignalBody = serde_json::from_str(r#"{"type":"reaction","emoji":"x"}"#).unwrap();
        assert_eq!(later, SignalBody::Unknown);
        let step = SignalBody::Step { text: Some("Drafting release notes".into()) };
        assert_eq!(serde_json::to_string(&step).unwrap(), r#"{"type":"step","text":"Drafting release notes"}"#);
        assert_eq!(serde_json::to_string(&SignalBody::Step { text: None }).unwrap(), r#"{"type":"step"}"#);
    }

    #[test]
    fn a_step_round_trips_signed_and_sealed() {
        let (private, public) = new_signing_key().unwrap();
        let key = random(AEAD_KEY_BYTES).unwrap();
        let signal = signed(&private, SignalBody::Step { text: step_text("Drafting release notes") });
        let opened = open(&key, "room", 4, &seal(&key, "room", 4, &signal).unwrap()).unwrap();
        assert_eq!(opened.content.body, SignalBody::Step { text: Some("Drafting release notes".into()) });
        assert!(opened.check("room", 4, &public).is_ok());
    }

    /// A presence body from before steps decodes, and a client from before steps decodes a step as
    /// an unknown type, whose signature then fails its check, so it drops it.
    #[test]
    fn older_and_newer_bodies_stay_apart() {
        let old: SignalBody = serde_json::from_str(r#"{"type":"presence","state":"working","readSeq":3}"#).unwrap();
        assert_eq!(old, SignalBody::Presence { state: PresenceState::Working, read_seq: Some(3) });
        let presence = serde_json::to_string(&SignalBody::Presence { state: PresenceState::Working, read_seq: None }).unwrap();
        assert_eq!(presence, r#"{"type":"presence","state":"working"}"#, "a heartbeat while working is unchanged");

        let (private, public) = new_signing_key().unwrap();
        let step = signed(&private, SignalBody::Step { text: Some("Testing".into()) });
        let mut as_older = step.clone();
        as_older.content.body = SignalBody::Unknown;
        assert!(as_older.check("room", 4, &public).is_err());
    }

    #[test]
    fn a_step_is_one_trimmed_line_of_eighty_characters_at_most() {
        assert_eq!(step_text("  Drafting\n release\tnotes  ").as_deref(), Some("Drafting release notes"));
        assert_eq!(step_text(" \n "), None);
        assert_eq!(step_text(&"é".repeat(STEP_MAX_CHARS)).map(|text| text.chars().count()), Some(STEP_MAX_CHARS));
        assert_eq!(step_text(&"a".repeat(STEP_MAX_CHARS + 1)), None);
        assert_eq!(step_text("bell\u{7}ring").as_deref(), Some("bell ring"));
    }
}
