//! Safety numbers: two members compare a 60 digit number, read aloud or side by side, to make
//! sure no one stands between their devices. Both sides compute the same number from the two
//! devices' signing keys, the ones MLS checks every message against. A member the person checked
//! shows as verified on each of the person's devices.

use buccanet_protocol::crypto::sha256;
use serde_json::json;

use crate::client::Client;
use crate::error::SdkError;
use crate::prefs::Pref;
use crate::trust::pinned_key;

/// The number two keys share: 12 groups of 5 digits, the same whichever side computes it.
pub fn safety_number(a: &[u8], b: &[u8]) -> String {
    let (low, high) = if a <= b { (a, b) } else { (b, a) };
    let mut bytes = Vec::new();
    for round in [b"buccanet safety v1\x01", b"buccanet safety v1\x02"] {
        bytes.extend(sha256(&[round.as_slice(), low, high].concat()));
    }
    bytes
        .chunks(5)
        .take(12)
        .map(|chunk| {
            let value = chunk.iter().fold(0u64, |value, byte| (value << 8) | u64::from(*byte));
            format!("{:05}", value % 100_000)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Client {
    /// The safety number of this device and another member's, from the key pinned for it.
    pub async fn safety_number(&self, device_id: &str) -> Result<String, SdkError> {
        let inner = self.inner.lock().await;
        let theirs =
            pinned_key(&inner.state.pins, device_id).ok_or_else(|| SdkError::Invalid("this device knows no key for that member".into()))?;
        Ok(safety_number(&inner.state.identity.public_key, &theirs))
    }

    /// Marks a member's device as checked by its safety number, on each of the person's devices.
    pub async fn set_verified(&self, device_id: &str, verified: bool) -> Result<(), SdkError> {
        self.set_pref(Pref::Verified(device_id.into()), json!(verified)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_read_the_same_sixty_digits() {
        let (ada, bob) = (vec![1u8; 32], vec![2u8; 32]);
        let number = safety_number(&ada, &bob);
        assert_eq!(number, safety_number(&bob, &ada));
        assert_eq!(number.replace(' ', "").len(), 60);
        assert_ne!(number, safety_number(&ada, &[3u8; 32]));
    }
}
