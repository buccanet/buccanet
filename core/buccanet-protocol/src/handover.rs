//! An admin that leaves a room it alone administers hands the role on. The relay takes a new
//! admin key only from an admin it knows, so the leaving admin makes the successor an admin in
//! the MLS group, makes a fresh admin key for it, registers that key with the relay, and seals
//! the key in an `admin_handover` envelope to the HPKE invite key of the successor's person. Only
//! the device the handover names adopts the key, and only from a room admin.

use serde::{Deserialize, Serialize};

use crate::crypto::{self, CryptoError, Sealed};

const LABEL: &[u8] = b"buccanet admin handover v1\0";

/// The `admin_handover` envelope: the successor's device and its sealed admin key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminHandover {
    pub device_id: String,
    pub sealed: Sealed,
}

/// The admin key pairs a handover carries: the Ed25519 key that signs admin requests and the HPKE
/// key join requests are sealed to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandedKey {
    #[serde(with = "crate::b64")]
    pub key_private: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub key: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub request_private: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub request_key: Vec<u8>,
    /// The request key pairs of the admins before, so the successor opens the join requests
    /// already sealed to them and those that come through the links they made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inherited: Vec<RequestPair>,
}

/// An HPKE key pair join requests are sealed to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestPair {
    #[serde(with = "crate::b64")]
    pub private: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub public: Vec<u8>,
}

/// The HPKE info: the label, the room id, a zero byte and the successor's device id.
fn info(room_id: &str, device_id: &str) -> Vec<u8> {
    [LABEL, room_id.as_bytes(), &[0], device_id.as_bytes()].concat()
}

/// Seals `key` for the device `device_id` of the person whose invite key is `invite_key`.
pub fn seal(invite_key: &[u8], room_id: &str, device_id: &str, key: &HandedKey) -> Result<AdminHandover, CryptoError> {
    let plaintext = serde_json::to_vec(key).map_err(|_| CryptoError::Provider)?;
    Ok(AdminHandover { device_id: device_id.to_string(), sealed: crypto::seal(invite_key, &info(room_id, device_id), &plaintext)? })
}

/// Opens a handover with the private invite key of the successor's person.
pub fn open(invite_private: &[u8], room_id: &str, handover: &AdminHandover) -> Result<HandedKey, CryptoError> {
    let plaintext = crypto::open(invite_private, &info(room_id, &handover.device_id), &handover.sealed)?;
    serde_json::from_slice(&plaintext).map_err(|_| CryptoError::Open)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handover_opens_for_its_room_and_device_only() {
        let (private, public) = crypto::new_hpke_key().unwrap();
        let key = HandedKey {
            key_private: vec![1; 32],
            key: vec![2; 32],
            request_private: vec![3; 32],
            request_key: vec![4; 32],
            inherited: Vec::new(),
        };
        let handover = seal(&public, "room", "bob", &key).unwrap();
        assert_eq!(open(&private, "room", &handover).unwrap(), key);
        assert_eq!(open(&private, "other", &handover), Err(CryptoError::Open));
        let renamed = AdminHandover { device_id: "eve".into(), ..handover };
        assert_eq!(open(&private, "room", &renamed), Err(CryptoError::Open), "the device id is bound to the seal");
    }
}
