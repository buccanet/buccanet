//! A relay's certificate of a device: its signature over the device id it assigned and the
//! device's signing key. A join request carries it inside the sealed payload, so the admins who
//! open the request know the device id is not borrowed, while the relay never reads who asks.

use serde::{Deserialize, Serialize};

use crate::crypto::{self, CryptoError};

const SIGNATURE_LABEL: &[u8] = b"buccanet device certificate v1\0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCertificate {
    pub device_id: String,
    #[serde(with = "crate::b64")]
    pub public_key: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

fn signed_bytes(device_id: &str, public_key: &[u8]) -> Vec<u8> {
    [SIGNATURE_LABEL, device_id.as_bytes(), b"\0", public_key].concat()
}

impl DeviceCertificate {
    /// Signs a device's id and key with the relay's certificate key.
    pub fn issue(relay_private: &[u8], device_id: &str, public_key: &[u8]) -> Result<Self, CryptoError> {
        let signature = crypto::sign(relay_private, &signed_bytes(device_id, public_key))?;
        Ok(Self { device_id: device_id.to_string(), public_key: public_key.to_vec(), signature })
    }

    pub fn check(&self, relay_public: &[u8]) -> Result<(), CryptoError> {
        crypto::verify(relay_public, &signed_bytes(&self.device_id, &self.public_key), &self.signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_certificate_holds_for_its_relay_device_and_key_only() {
        let (relay, relay_key) = crypto::new_signing_key().unwrap();
        let certificate = DeviceCertificate::issue(&relay, "dev", &[7; 32]).unwrap();
        assert!(certificate.check(&relay_key).is_ok());
        let (_, other_relay) = crypto::new_signing_key().unwrap();
        assert!(certificate.check(&other_relay).is_err());
        let borrowed = DeviceCertificate { device_id: "someone-else".into(), ..certificate.clone() };
        assert!(borrowed.check(&relay_key).is_err());
        let rekeyed = DeviceCertificate { public_key: vec![8; 32], ..certificate };
        assert!(rekeyed.check(&relay_key).is_err());
    }
}
