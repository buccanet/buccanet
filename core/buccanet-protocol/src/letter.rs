//! Letters: what one person leaves in another's sealed mailbox (`mailbox.rs`). A letter carries
//! the sender's card and an invitation to a room, is signed by a device of the sender's person,
//! and is sealed with HPKE to the recipient's invite key, bound to the mailbox it goes to.

use serde::{Deserialize, Serialize};

use crate::crypto::{self, CryptoError, Sealed};
use crate::person::{PersonCard, verify_chain};

const LETTER_LABEL: &[u8] = b"buccanet letter v1\0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum LetterBody {
    /// An invitation to a room: a direct chat between the two persons, or a group room.
    #[serde(rename_all = "camelCase")]
    Invitation { room_id: String, invite: String, direct: bool, title: Option<String> },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Letter {
    pub from: PersonCard,
    pub body: LetterBody,
    pub sent_at_ms: u64,
    /// The device of the sender's person that signed the letter.
    pub signer: String,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LetterError {
    #[error("the letter does not open with this key")]
    Open,
    #[error("the letter is not valid: {0}")]
    Invalid(String),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
}

fn info(mailbox_id: &[u8]) -> Vec<u8> {
    [LETTER_LABEL, mailbox_id].concat()
}

impl Letter {
    /// What the signer signs: the mailbox, the sender's person, the body and the time.
    pub fn signed_bytes(mailbox_id: &[u8], from_person: &str, body: &LetterBody, sent_at_ms: u64) -> Vec<u8> {
        let content = serde_json::to_vec(&(from_person, body, sent_at_ms)).expect("a letter always serializes");
        [info(mailbox_id), content].concat()
    }

    /// Checks that a device of the sender's roster signed the letter for this mailbox.
    pub fn check(&self, mailbox_id: &[u8]) -> Result<(), LetterError> {
        let roster = verify_chain(&self.from.chain).map_err(|error| LetterError::Invalid(error.to_string()))?;
        let signer = roster.device(&self.signer).ok_or_else(|| LetterError::Invalid("its signer is not a device of its sender".into()))?;
        let bytes = Self::signed_bytes(mailbox_id, &roster.person_id, &self.body, self.sent_at_ms);
        crypto::verify(&signer.public_key, &bytes, &self.signature)
            .map_err(|_| LetterError::Invalid("its signature does not check out".into()))
    }
}

/// Seals a letter to the recipient's invite key, for one mailbox.
pub fn seal(invite_key: &[u8], mailbox_id: &[u8], letter: &Letter) -> Result<Vec<u8>, LetterError> {
    let plaintext = serde_json::to_vec(letter).map_err(|error| LetterError::Invalid(error.to_string()))?;
    let sealed = crypto::seal(invite_key, &info(mailbox_id), &plaintext)?;
    serde_json::to_vec(&sealed).map_err(|error| LetterError::Invalid(error.to_string()))
}

pub fn open(invite_private: &[u8], mailbox_id: &[u8], bytes: &[u8]) -> Result<Letter, LetterError> {
    let sealed: Sealed = serde_json::from_slice(bytes).map_err(|_| LetterError::Open)?;
    let plaintext = crypto::open(invite_private, &info(mailbox_id), &sealed).map_err(|_| LetterError::Open)?;
    serde_json::from_slice(&plaintext).map_err(|error| LetterError::Invalid(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::DeviceKind;
    use crate::crypto::{new_hpke_key, new_signing_key, sign};
    use crate::person::{PersonAbout, PersonDevice, RosterChange, RosterLink};

    fn card_of(private: &[u8], public: &[u8]) -> PersonCard {
        let change = RosterChange::Add { device: PersonDevice { device_id: "ada".into(), public_key: public.to_vec() } };
        let signature = sign(private, &RosterLink::signed_bytes(0, &Vec::new(), &change, "ada")).unwrap();
        let link = RosterLink { version: 0, prev: Vec::new(), change, signer: "ada".into(), signature, added_signature: None };
        let person_id = verify_chain(std::slice::from_ref(&link)).unwrap().person_id;
        let about = PersonAbout {
            person_id,
            name: "Ada".into(),
            kind: DeviceKind::Human,
            invite_key: vec![1],
            mailbox_id: None,
            version: 1,
            signer: "ada".into(),
            signature: Vec::new(),
        };
        PersonCard { chain: vec![link], about, certificates: Vec::new() }
    }

    #[test]
    fn a_letter_opens_for_its_mailbox_and_checks_against_its_sender() {
        let (private, public) = new_signing_key().unwrap();
        let from = card_of(&private, &public);
        let body = LetterBody::Invitation { room_id: "room".into(), invite: "https://x/join/t#k".into(), direct: true, title: None };
        let signature = sign(&private, &Letter::signed_bytes(b"box", &from.about.person_id, &body, 5)).unwrap();
        let letter = Letter { from, body, sent_at_ms: 5, signer: "ada".into(), signature };
        let (recipient_private, recipient_public) = new_hpke_key().unwrap();
        let sealed = seal(&recipient_public, b"box", &letter).unwrap();
        let opened = open(&recipient_private, b"box", &sealed).unwrap();
        assert_eq!(opened, letter);
        assert!(opened.check(b"box").is_ok());
        assert!(opened.check(b"other box").is_err(), "a letter moved to another mailbox does not check out");
        assert_eq!(open(&recipient_private, b"other box", &sealed), Err(LetterError::Open));
        let mut forged = opened.clone();
        forged.body = LetterBody::Invitation { room_id: "trap".into(), invite: "https://x/join/u#k".into(), direct: true, title: None };
        assert!(forged.check(b"box").is_err());
    }
}
