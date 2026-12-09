//! Sealed mailboxes: where an invitation waits for a person who may be offline. A mailbox has a
//! random id its owner chose and the hash of a secret only its owner holds; a letter is sealed to
//! the person (`letter.rs`) and posted with a credential presentation and no device token. The
//! relay stores neither who wrote a letter nor whose mailbox it is.

use serde::{Deserialize, Serialize};

/// Bytes of a mailbox id and of its secret.
pub const MAILBOX_ID_BYTES: usize = 32;
/// The largest sealed letter a relay keeps.
pub const SEALED_LETTER_MAX: usize = 16 * 1024;
/// Letters one mailbox holds at most until its owner reads and deletes them.
pub const LETTERS_PER_MAILBOX: u64 = 200;
/// Days a letter waits before the relay deletes it.
pub const LETTER_DAYS: u64 = 7;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateMailbox {
    #[serde(with = "crate::b64")]
    pub mailbox_id: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub secret_hash: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub presentation: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostLetter {
    #[serde(with = "crate::b64")]
    pub mailbox_id: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub presentation: Vec<u8>,
}

/// The owner's proof for a mailbox: what follows it on a stream, and deletes from it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchMailbox {
    #[serde(with = "crate::b64")]
    pub mailbox_id: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub secret: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteLetters {
    #[serde(flatten)]
    pub mailbox: WatchMailbox,
    pub letter_ids: Vec<String>,
}

/// A letter waiting in a mailbox, as `POST /mailboxes/letters` lists it to the mailbox's owner.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitingLetter {
    pub letter_id: String,
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
}

/// The answer of `POST /mailboxes/letters`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitingLetters {
    pub letters: Vec<WaitingLetter>,
}
