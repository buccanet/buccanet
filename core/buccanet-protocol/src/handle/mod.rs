//! One time friend names ("handles"): a person leaves its card on the relay under a name such as
//! `@funnyMonkey` for ten minutes, and the first device that claims the name takes the card and
//! deletes it. Argon2id turns the name into 64 bytes: the first 32 are the id the relay stores
//! the card under, the last 32 the AES-256-GCM key that seals it, which never leaves a device.
//! Anyone who holds the word lists can try names while one lives, so the relay rate limits both
//! routes with anonymous credentials, and a contact link stays the private way (`docs/PRIVACY.md`).

mod names;

use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};

use crate::crypto::{self, CryptoError};

pub use names::{HandleName, adjectives, animals};

/// Seconds a card waits on the relay for its claim.
pub const HANDLE_TTL_SECS: u64 = 600;
/// Bytes of the id the relay stores a card under.
pub const HANDLE_ID_BYTES: usize = 32;
/// The largest sealed card a relay keeps.
pub const SEALED_HANDLE_MAX: usize = 32 * 1024;
/// Argon2id costs: 32 MiB and three passes, about 45 ms on a laptop and 100 ms on a phone, so that
/// trying every name costs hours of computing.
pub const ARGON2_MEMORY_KIB: u32 = 32 * 1024;
pub const ARGON2_PASSES: u32 = 3;
const SALT: &[u8] = b"buccanet handle v1";
const SEAL_LABEL: &[u8] = b"buccanet handle v1\0";

/// What a name derives to: the id sent to the relay and the key kept on the device.
#[derive(Clone, PartialEq, Eq)]
pub struct HandleKeys {
    pub id: Vec<u8>,
    key: Vec<u8>,
}

impl std::fmt::Debug for HandleKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HandleKeys").field("id", &crate::b64::encode(&self.id)).finish_non_exhaustive()
    }
}

/// Argon2id of the normalized name (`funny-monkey`) under the fixed salt.
pub fn derive(name: &HandleName) -> HandleKeys {
    let params = Params::new(ARGON2_MEMORY_KIB, ARGON2_PASSES, 1, Some(2 * HANDLE_ID_BYTES)).expect("the handle costs are valid");
    let mut out = [0u8; 2 * HANDLE_ID_BYTES];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(name.normalized().as_bytes(), SALT, &mut out)
        .expect("the handle salt and output length are valid");
    let (id, key) = out.split_at(HANDLE_ID_BYTES);
    HandleKeys { id: id.to_vec(), key: key.to_vec() }
}

fn associated_data(id: &[u8]) -> Vec<u8> {
    [SEAL_LABEL, id].concat()
}

/// Seals a card under the name's key, bound to its id.
pub fn seal(keys: &HandleKeys, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    crypto::aead_seal(&keys.key, &associated_data(&keys.id), plaintext)
}

pub fn open(keys: &HandleKeys, sealed: &[u8]) -> Result<Vec<u8>, CryptoError> {
    crypto::aead_open(&keys.key, &associated_data(&keys.id), sealed)
}

/// `POST /handles`: leaves a sealed card under an id for `HANDLE_TTL_SECS`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateHandle {
    #[serde(with = "crate::b64")]
    pub id: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub presentation: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandleCreated {
    pub expires_at: String,
}

/// `POST /handles/claim`: takes the sealed card and deletes it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaimHandle {
    #[serde(with = "crate::b64")]
    pub id: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub presentation: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandleClaimed {
    #[serde(with = "crate::b64")]
    pub sealed: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vectors that pin the derivation, from the reference implementation (`argon2 "buccanet handle v1" -id -t 3
    /// -k 32768 -p 1 -l 64`): a change of costs, salt or name form breaks every name in use.
    #[test]
    fn a_name_derives_the_same_id_and_key_everywhere() {
        let keys = derive(&HandleName::parse("@funnyMonkey").unwrap());
        assert_eq!(crate::b64::encode(&keys.id), "xcr3I8uaJiezC80fY2Op3AUkxQoYcjsClzUGTG5-Ciw");
        assert_eq!(crate::b64::encode(&keys.key), "Vea4tlx2VOvxBGtR-pjJhSzMdF5Nf6eYFpqMyiyf9KQ");
        let other = derive(&HandleName::parse("absurd bird").unwrap());
        assert_eq!(crate::b64::encode(&other.id), "qHenX5TUsm-m7A84QCkflTdUeEX3GWcSqfm3STwLyIk");
        assert_eq!(crate::b64::encode(&other.key), "ilWREW3V_NfPlF_FEkLA5kwqYX3NCUhh9CpRqKehrzQ");
    }

    #[test]
    fn a_card_opens_with_its_name_only() {
        let name = HandleName::parse("@funnyMonkey").unwrap();
        let keys = derive(&name);
        let sealed = seal(&keys, b"card").unwrap();
        assert_eq!(open(&keys, &sealed).unwrap(), b"card");
        let stranger = derive(&HandleName::parse("@happyOtter").unwrap());
        assert_eq!(open(&stranger, &sealed), Err(CryptoError::Open));
        let moved = HandleKeys { id: stranger.id.clone(), key: keys.key.clone() };
        assert_eq!(open(&moved, &sealed), Err(CryptoError::Open), "the card is bound to its id");
    }

    #[test]
    fn bodies_carry_binary_fields_in_base64() {
        let body = ClaimHandle { id: vec![1, 2, 3], presentation: vec![4] };
        assert_eq!(serde_json::to_string(&body).unwrap(), r#"{"id":"AQID","presentation":"BA"}"#);
    }
}
