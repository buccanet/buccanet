//! The primitives a client and a relay share outside MLS, from the crypto provider MLS already
//! uses: Ed25519 signatures, HPKE (X25519, HKDF SHA-256, AES-128-GCM, the ciphersuite's own),
//! AES-GCM under a shared key, and SHA-256.

use openmls_rust_crypto::RustCrypto;
use openmls_traits::crypto::OpenMlsCrypto;
use openmls_traits::random::OpenMlsRand;
use openmls_traits::types::{AeadType, HashType, HpkeAeadType, HpkeCiphertext, HpkeConfig, HpkeKdfType, HpkeKemType, SignatureScheme};
use serde::{Deserialize, Serialize};

const HPKE: HpkeConfig = HpkeConfig(HpkeKemType::DhKem25519, HpkeKdfType::HkdfSha256, HpkeAeadType::AesGcm128);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CryptoError {
    #[error("the signature does not check out")]
    Signature,
    #[error("the sealed bytes do not open with this key")]
    Open,
    #[error("the crypto provider failed")]
    Provider,
}

fn provider() -> RustCrypto {
    RustCrypto::default()
}

/// A fresh Ed25519 key pair: (private, public).
pub fn new_signing_key() -> Result<(Vec<u8>, Vec<u8>), CryptoError> {
    provider().signature_key_gen(SignatureScheme::ED25519).map_err(|_| CryptoError::Provider)
}

pub fn sign(private: &[u8], bytes: &[u8]) -> Result<Vec<u8>, CryptoError> {
    provider().sign(SignatureScheme::ED25519, bytes, private).map_err(|_| CryptoError::Provider)
}

pub fn verify(public: &[u8], bytes: &[u8], signature: &[u8]) -> Result<(), CryptoError> {
    provider().verify_signature(SignatureScheme::ED25519, bytes, public, signature).map_err(|_| CryptoError::Signature)
}

/// A fresh HPKE key pair: (private, public).
pub fn new_hpke_key() -> Result<(Vec<u8>, Vec<u8>), CryptoError> {
    let crypto = provider();
    let seed = random(32)?;
    let pair = crypto.derive_hpke_keypair(HPKE, &seed).map_err(|_| CryptoError::Provider)?;
    Ok((pair.private.to_vec(), pair.public))
}

/// One HPKE ciphertext for one recipient key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sealed {
    #[serde(with = "crate::b64")]
    pub kem_output: Vec<u8>,
    #[serde(with = "crate::b64")]
    pub ciphertext: Vec<u8>,
}

pub fn seal(public: &[u8], info: &[u8], plaintext: &[u8]) -> Result<Sealed, CryptoError> {
    let sealed = provider().hpke_seal(HPKE, public, info, &[], plaintext).map_err(|_| CryptoError::Provider)?;
    Ok(Sealed { kem_output: sealed.kem_output.as_slice().to_vec(), ciphertext: sealed.ciphertext.as_slice().to_vec() })
}

pub fn open(private: &[u8], info: &[u8], sealed: &Sealed) -> Result<Vec<u8>, CryptoError> {
    let input = HpkeCiphertext { kem_output: sealed.kem_output.clone().into(), ciphertext: sealed.ciphertext.clone().into() };
    provider().hpke_open(HPKE, &input, private, info, &[]).map_err(|_| CryptoError::Open)
}

/// Bytes of an AES-128-GCM key, and of the nonce `aead_seal` puts before its ciphertext.
pub const AEAD_KEY_BYTES: usize = 16;
/// Bytes of an AES-256-GCM key.
pub const AEAD_256_KEY_BYTES: usize = 32;
const AEAD_NONCE_BYTES: usize = 12;

/// AES-128-GCM for a 16 byte key, AES-256-GCM for a 32 byte key.
fn aead_type(key: &[u8]) -> Result<AeadType, CryptoError> {
    match key.len() {
        AEAD_KEY_BYTES => Ok(AeadType::Aes128Gcm),
        AEAD_256_KEY_BYTES => Ok(AeadType::Aes256Gcm),
        _ => Err(CryptoError::Provider),
    }
}

/// AES-GCM under `key` with a fresh nonce, returned before the ciphertext.
pub fn aead_seal(key: &[u8], aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let nonce = random(AEAD_NONCE_BYTES)?;
    let sealed = provider().aead_encrypt(aead_type(key)?, key, plaintext, &nonce, aad).map_err(|_| CryptoError::Provider)?;
    Ok([nonce, sealed].concat())
}

pub fn aead_open(key: &[u8], aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if sealed.len() <= AEAD_NONCE_BYTES {
        return Err(CryptoError::Open);
    }
    let (nonce, ciphertext) = sealed.split_at(AEAD_NONCE_BYTES);
    provider().aead_decrypt(aead_type(key)?, key, ciphertext, nonce, aad).map_err(|_| CryptoError::Open)
}

pub fn sha256(bytes: &[u8]) -> Vec<u8> {
    provider().hash(HashType::Sha2_256, bytes).expect("SHA-256 is always available")
}

pub fn random(len: usize) -> Result<Vec<u8>, CryptoError> {
    provider().random_vec(len).map_err(|_| CryptoError::Provider)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_and_sealed_bytes_hold_only_for_their_keys() {
        let (private, public) = new_signing_key().unwrap();
        let signature = sign(&private, b"hello").unwrap();
        assert!(verify(&public, b"hello", &signature).is_ok());
        assert_eq!(verify(&public, b"hullo", &signature), Err(CryptoError::Signature));

        let (secret, key) = new_hpke_key().unwrap();
        let sealed = seal(&key, b"info", b"payload").unwrap();
        assert_eq!(open(&secret, b"info", &sealed).unwrap(), b"payload");
        assert_eq!(open(&secret, b"other info", &sealed), Err(CryptoError::Open));
        let (stranger, _) = new_hpke_key().unwrap();
        assert_eq!(open(&stranger, b"info", &sealed), Err(CryptoError::Open));
        assert_eq!(sha256(b"").len(), 32);
    }

    #[test]
    fn aead_opens_with_its_key_and_associated_data_only() {
        let key = random(AEAD_KEY_BYTES).unwrap();
        let sealed = aead_seal(&key, b"room", b"payload").unwrap();
        assert_eq!(aead_open(&key, b"room", &sealed).unwrap(), b"payload");
        assert_eq!(aead_open(&key, b"other room", &sealed), Err(CryptoError::Open));
        assert_eq!(aead_open(&random(AEAD_KEY_BYTES).unwrap(), b"room", &sealed), Err(CryptoError::Open));
        assert_eq!(aead_open(&key, b"room", &sealed[..12]), Err(CryptoError::Open));
        assert_ne!(aead_seal(&key, b"room", b"payload").unwrap(), sealed);
        let long = random(AEAD_256_KEY_BYTES).unwrap();
        assert_eq!(aead_open(&long, b"room", &aead_seal(&long, b"room", b"payload").unwrap()).unwrap(), b"payload");
        assert_eq!(aead_open(&long[..AEAD_KEY_BYTES], b"room", &aead_seal(&long, b"room", b"payload").unwrap()), Err(CryptoError::Open));
        assert_eq!(aead_seal(&long[..20], b"room", b"payload"), Err(CryptoError::Provider));
    }
}
