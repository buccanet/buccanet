//! A member's name and kind, signed by its own device key. Profiles travel inside rooms, as
//! MLS application messages, so names reach members without the relay ever holding them. Any
//! member may pass a profile on: the signature, checked against the signing key of the
//! device's leaf in the room's MLS tree, proves who wrote it.

use serde::{Deserialize, Serialize};

use crate::api::DeviceKind;

/// Longest device name, in characters, as the relay accepted it at registration.
pub const PROFILE_NAME_MAX_CHARS: usize = 60;
/// Most profiles one envelope carries: as many as a room holds members.
pub const PROFILES_MAX: usize = 1000;

/// Prefix of the signed bytes, so a profile signature can never pass for another signature
/// made with the same key.
const SIGNATURE_LABEL: &[u8] = b"buccanet profile v1\0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub device_id: String,
    pub name: String,
    pub kind: DeviceKind,
    /// Grows with each rename; a member keeps the highest version it has checked.
    pub version: u64,
    /// Ed25519 signature of [`Profile::signed_bytes`] by the device's MLS signing key.
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SignedFields<'a> {
    device_id: &'a str,
    name: &'a str,
    kind: DeviceKind,
    version: u64,
}

impl Profile {
    /// The bytes a device signs for a profile with these fields.
    pub fn signed_bytes(device_id: &str, name: &str, kind: DeviceKind, version: u64) -> Vec<u8> {
        let fields = SignedFields { device_id, name, kind, version };
        let json = serde_json::to_vec(&fields).expect("profile fields serialize");
        [SIGNATURE_LABEL, json.as_slice()].concat()
    }

    /// The bytes this profile's signature covers.
    pub fn content(&self) -> Vec<u8> {
        Self::signed_bytes(&self.device_id, &self.name, self.kind, self.version)
    }

    /// A name members can display: present, and within the registration bound.
    pub fn name_fits(name: &str) -> bool {
        !name.trim().is_empty() && name.chars().count() <= PROFILE_NAME_MAX_CHARS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signed_bytes_name_every_field() {
        let base = Profile::signed_bytes("dev", "Ada", DeviceKind::Agent, 1);
        assert!(base.starts_with(SIGNATURE_LABEL));
        assert_ne!(base, Profile::signed_bytes("dev", "Ada", DeviceKind::Human, 1));
        assert_ne!(base, Profile::signed_bytes("dev", "Ada", DeviceKind::Agent, 2));
        assert_ne!(base, Profile::signed_bytes("other", "Ada", DeviceKind::Agent, 1));
        assert!(Profile::name_fits("ocr-tosafot-c"));
        assert!(!Profile::name_fits("  "));
        assert!(!Profile::name_fits(&"n".repeat(PROFILE_NAME_MAX_CHARS + 1)));
    }
}
