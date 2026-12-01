//! Requests a room admin signs: the relay checks them against the room's admin keys, which are
//! pseudonymous keys each admin generates for that room only, so the relay learns which admin
//! key acted, never which device holds it.

use serde::{Deserialize, Serialize};

use crate::crypto::{self, CryptoError};

const SIGNATURE_LABEL: &[u8] = b"buccanet admin v1\0";
/// Bytes of a request nonce. The relay refuses a nonce it saw in the room.
pub const NONCE_BYTES: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdminAuth {
    /// The admin key that signs, as the relay lists it for the room.
    #[serde(with = "crate::b64")]
    pub key: Vec<u8>,
    /// The room epoch the admin acts in; the relay refuses another one.
    pub epoch: u64,
    #[serde(with = "crate::b64")]
    pub nonce: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

/// An admin request: the action as a JSON string, so the signed bytes are the bytes sent.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Signed {
    pub admin: AdminAuth,
    pub payload: String,
}

fn signed_bytes(room_id: &str, epoch: u64, nonce: &[u8], payload: &str) -> Vec<u8> {
    [SIGNATURE_LABEL, room_id.as_bytes(), b"\0", &epoch.to_be_bytes(), nonce, payload.as_bytes()].concat()
}

impl Signed {
    /// Signs `payload` for `room_id` at `epoch` with an admin key pair.
    pub fn new(private: &[u8], public: &[u8], room_id: &str, epoch: u64, payload: String) -> Result<Self, CryptoError> {
        let nonce = crypto::random(NONCE_BYTES)?;
        let signature = crypto::sign(private, &signed_bytes(room_id, epoch, &nonce, &payload))?;
        Ok(Self { admin: AdminAuth { key: public.to_vec(), epoch, nonce, signature }, payload })
    }

    /// Checks the signature for `room_id`; the caller checks the key, the epoch and the nonce.
    pub fn check(&self, room_id: &str) -> Result<(), CryptoError> {
        let bytes = signed_bytes(room_id, self.admin.epoch, &self.admin.nonce, &self.payload);
        crypto::verify(&self.admin.key, &bytes, &self.admin.signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_request_holds_for_its_room_epoch_and_payload() {
        let (private, public) = crypto::new_signing_key().unwrap();
        let signed = Signed::new(&private, &public, "room", 3, "{\"type\":\"reject\"}".into()).unwrap();
        assert!(signed.check("room").is_ok());
        assert!(signed.check("other").is_err());
        let replayed = Signed { admin: AdminAuth { epoch: 4, ..signed.admin.clone() }, ..signed.clone() };
        assert!(replayed.check("room").is_err());
        let altered = Signed { payload: "{\"type\":\"approve\"}".into(), ..signed };
        assert!(altered.check("room").is_err());
    }
}
