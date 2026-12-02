//! Join requests sealed to a room's admins. The requester encrypts its key package, its relay
//! certificate and its profile once for each admin's request key, so the relay stores who asked
//! without being able to read it, and members who are not admins never see it.

use serde::{Deserialize, Serialize};

use crate::certificate::DeviceCertificate;
use crate::crypto::{self, CryptoError, Sealed};
use crate::person::PersonCard;
use crate::profile::Profile;

const INFO_LABEL: &[u8] = b"buccanet join v1\0";

/// What an admin reads of a join request once opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinPayload {
    #[serde(with = "crate::b64")]
    pub key_package: Vec<u8>,
    pub certificate: DeviceCertificate,
    pub profile: Profile,
    /// The requester's person card, so an admin that holds an older one sees the person's devices now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<PersonCard>,
}

/// The payload sealed for one admin request key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SealedFor {
    #[serde(with = "crate::b64")]
    pub request_key: Vec<u8>,
    pub sealed: Sealed,
}

/// Most admin request keys one request is sealed for.
pub const SEALED_FOR_MAX: usize = 32;

fn info(room_id: &str) -> Vec<u8> {
    [INFO_LABEL, room_id.as_bytes()].concat()
}

/// Seals `payload` for every request key of the room's admins.
pub fn seal(payload: &JoinPayload, room_id: &str, request_keys: &[Vec<u8>]) -> Result<Vec<SealedFor>, CryptoError> {
    let plaintext = serde_json::to_vec(payload).map_err(|_| CryptoError::Provider)?;
    request_keys
        .iter()
        .map(|key| Ok(SealedFor { request_key: key.clone(), sealed: crypto::seal(key, &info(room_id), &plaintext)? }))
        .collect()
}

/// Opens the part sealed for this admin's request key.
pub fn open(sealed: &[SealedFor], room_id: &str, private: &[u8], public: &[u8]) -> Result<JoinPayload, CryptoError> {
    let part = sealed.iter().find(|part| part.request_key == public).ok_or(CryptoError::Open)?;
    let plaintext = crypto::open(private, &info(room_id), &part.sealed)?;
    serde_json::from_slice(&plaintext).map_err(|_| CryptoError::Open)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::DeviceKind;

    #[test]
    fn each_admin_opens_its_own_part_for_its_room_only() {
        let (ada, ada_key) = crypto::new_hpke_key().unwrap();
        let (bob, bob_key) = crypto::new_hpke_key().unwrap();
        let profile = Profile { device_id: "d".into(), name: "Eve".into(), kind: DeviceKind::Agent, version: 1, signature: vec![1; 64] };
        let certificate = DeviceCertificate { device_id: "d".into(), public_key: vec![2; 32], signature: vec![3; 64] };
        let payload = JoinPayload { key_package: vec![4; 10], certificate, profile, card: None };
        let sealed = seal(&payload, "room", &[ada_key.clone(), bob_key.clone()]).unwrap();
        assert_eq!(open(&sealed, "room", &ada, &ada_key).unwrap(), payload);
        assert_eq!(open(&sealed, "room", &bob, &bob_key).unwrap(), payload);
        assert!(open(&sealed, "other room", &ada, &ada_key).is_err());
        let (carol, carol_key) = crypto::new_hpke_key().unwrap();
        assert!(open(&sealed, "room", &carol, &carol_key).is_err());
    }
}
