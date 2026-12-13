//! A member's profile photo, signed by its own device key. Photos travel inside rooms as MLS
//! application messages, apart from the profile: a profile's signed bytes stay as older clients
//! check them, and a client that does not know the `photo` envelope skips it. Any member may
//! pass a photo on; the signature, checked against the signing key of the device's leaf in the
//! room's MLS tree, proves which device chose it.

use serde::{Deserialize, Serialize};

use crate::crypto::sha256;

/// Largest photo, in bytes, so that a photo envelope fits one relay message.
pub const PHOTO_MAX_BYTES: usize = 64 * 1024;

/// A photo envelope is padded to a multiple of this size, less [`PHOTO_PAD_RESERVE`], so the
/// relay sees the size bucket of a photo and not its exact size.
pub const PHOTO_PAD_BUCKET: usize = 16 * 1024;
/// Room left in each bucket for the MLS framing, so a sealed photo spends no extra presentation.
pub const PHOTO_PAD_RESERVE: usize = 1024;

/// Prefix of the signed bytes, so a photo signature can never pass for another signature made
/// with the same key.
const SIGNATURE_LABEL: &[u8] = b"buccanet photo v1\0";

/// The image formats a photo may hold, told apart by their first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoFormat {
    Jpeg,
    Png,
    Webp,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PhotoError {
    #[error("a photo holds {PHOTO_MAX_BYTES} bytes at most")]
    TooLarge,
    #[error("a photo is a JPEG, PNG or WebP image")]
    Format,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    pub device_id: String,
    /// Grows with each change; a member keeps the highest version it has checked.
    pub version: u64,
    /// The image, or nothing when the device removed its photo.
    #[serde(with = "crate::b64")]
    pub bytes: Vec<u8>,
    /// Ed25519 signature of [`Photo::signed_bytes`] by the device's MLS signing key.
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
    /// The device sent this photo only to the rooms its person's audience covers, such as rooms of
    /// contacts. A member passing photos on to someone just let in leaves it out, and the device
    /// sends it again where the newcomer belongs to that audience. The signature does not cover
    /// it: it guides the members that pass photos on and proves nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub limited: bool,
}

/// The format of an image, from its first bytes.
pub fn format_of(bytes: &[u8]) -> Option<PhotoFormat> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(PhotoFormat::Jpeg);
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some(PhotoFormat::Png);
    }
    let webp = bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP";
    webp.then_some(PhotoFormat::Webp)
}

/// True for a JPEG, PNG or WebP image, read from its first bytes.
pub fn is_image(bytes: &[u8]) -> bool {
    format_of(bytes).is_some()
}

/// Bounds the image of a photo: empty for a removal, else a JPEG, PNG or WebP of 64 KB at most.
pub fn check_image(bytes: &[u8]) -> Result<(), PhotoError> {
    if bytes.len() > PHOTO_MAX_BYTES {
        return Err(PhotoError::TooLarge);
    }
    if bytes.is_empty() || format_of(bytes).is_some() {
        return Ok(());
    }
    Err(PhotoError::Format)
}

/// The id apps use for an image: its SHA-256 in lowercase hex.
pub fn content_id(bytes: &[u8]) -> String {
    sha256(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The length a photo envelope of `len` bytes is padded to.
pub fn padded_len(len: usize) -> usize {
    (len + PHOTO_PAD_RESERVE).div_ceil(PHOTO_PAD_BUCKET) * PHOTO_PAD_BUCKET - PHOTO_PAD_RESERVE
}

impl Photo {
    /// The bytes a device signs: the label, its device id, the version (8 bytes, big endian) and
    /// the SHA-256 of the image. The last two have a fixed length, so the device id is unambiguous.
    pub fn signed_bytes(device_id: &str, version: u64, bytes: &[u8]) -> Vec<u8> {
        [SIGNATURE_LABEL, device_id.as_bytes(), &version.to_be_bytes(), &sha256(bytes)].concat()
    }

    /// The bytes this photo's signature covers.
    pub fn content(&self) -> Vec<u8> {
        Self::signed_bytes(&self.device_id, self.version, &self.bytes)
    }

    /// True when the device removed its photo.
    pub fn removed(&self) -> bool {
        self.bytes.is_empty()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::crypto::{new_signing_key, sign, verify};

    /// The smallest bytes each format is recognised by, followed by a body.
    pub fn png(len: usize) -> Vec<u8> {
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        bytes.resize(len, 7);
        bytes
    }

    #[test]
    fn only_small_jpeg_png_and_webp_images_pass() {
        assert_eq!(format_of(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(PhotoFormat::Jpeg));
        assert_eq!(format_of(&png(16)), Some(PhotoFormat::Png));
        assert_eq!(format_of(b"RIFF\0\0\0\0WEBPVP8 "), Some(PhotoFormat::Webp));
        assert_eq!(format_of(b"RIFF\0\0\0\0WAVEfmt "), None);
        assert_eq!(format_of(b"GIF89a"), None);
        assert_eq!(check_image(&png(PHOTO_MAX_BYTES)), Ok(()));
        assert_eq!(check_image(&png(PHOTO_MAX_BYTES + 1)), Err(PhotoError::TooLarge));
        assert_eq!(check_image(b"<svg/>"), Err(PhotoError::Format));
        assert_eq!(check_image(&[]), Ok(()));
    }

    #[test]
    fn the_signature_covers_the_device_the_version_and_the_image() {
        let (private, public) = new_signing_key().unwrap();
        let image = png(100);
        let signature = sign(&private, &Photo::signed_bytes("dev", 2, &image)).unwrap();
        let photo = Photo { device_id: "dev".into(), version: 2, bytes: image, signature, limited: false };
        assert!(verify(&public, &photo.content(), &photo.signature).is_ok());
        let tampered = Photo { bytes: png(101), ..photo.clone() };
        assert!(verify(&public, &tampered.content(), &tampered.signature).is_err());
        let replayed = Photo { version: 3, ..photo.clone() };
        assert!(verify(&public, &replayed.content(), &replayed.signature).is_err());
        let moved = Photo { device_id: "other".into(), ..photo };
        assert!(verify(&public, &moved.content(), &moved.signature).is_err());
        assert!(Photo::signed_bytes("dev", 1, &[]).starts_with(SIGNATURE_LABEL));
    }

    #[test]
    fn ids_are_hex_digests_and_padding_fills_buckets() {
        assert_eq!(content_id(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(padded_len(1), PHOTO_PAD_BUCKET - PHOTO_PAD_RESERVE);
        assert_eq!(padded_len(PHOTO_PAD_BUCKET - PHOTO_PAD_RESERVE), PHOTO_PAD_BUCKET - PHOTO_PAD_RESERVE);
        assert_eq!(padded_len(PHOTO_PAD_BUCKET), 2 * PHOTO_PAD_BUCKET - PHOTO_PAD_RESERVE);
    }
}
