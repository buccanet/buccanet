//! Photos, videos, voice messages and files sent in a room. A text carries each attachment's
//! description: its kind, size, hash, a small thumbnail, and what a player needs before the bytes
//! arrive. The bytes follow in the room's log as `chunk` envelopes from the same sender, so they
//! are sealed by MLS like every message, wait on the relay no longer than the log, and live
//! afterwards only on the members' devices.

use serde::{Deserialize, Serialize};

use crate::message::is_message_id;

/// Bytes one chunk carries, so a sealed chunk stays under the relay's 100 KB.
pub const CHUNK_BYTES: usize = 64 * 1024;
/// The largest attachment, and the most attachments one message carries.
pub const ATTACHMENT_MAX_BYTES: u64 = 16 * 1024 * 1024;
pub const ATTACHMENTS_MAX: usize = 10;
/// The largest thumbnail, a JPEG, PNG or WebP image.
pub const THUMBNAIL_MAX_BYTES: usize = 8 * 1024;
/// The most points of a voice message's waveform, each from 0 to 255.
pub const WAVEFORM_MAX: usize = 64;
const MIME_MAX_CHARS: usize = 100;
const NAME_MAX_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AttachmentKind {
    Image,
    Video,
    /// A voice message recorded in the app.
    Voice,
    Audio,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    /// Drawn by the sender, as a message id; chunks name it.
    pub id: String,
    pub kind: AttachmentKind,
    pub mime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub size: u64,
    #[serde(with = "crate::b64")]
    pub sha256: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub waveform: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub thumbnail: Vec<u8>,
}

/// One piece of an attachment's bytes, in order from 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chunk {
    pub attachment: String,
    pub index: u32,
    #[serde(with = "crate::b64")]
    pub bytes: Vec<u8>,
}

/// How many chunks carry `size` bytes.
pub fn chunk_count(size: u64) -> u32 {
    size.div_ceil(CHUNK_BYTES as u64).max(1) as u32
}

impl Attachment {
    pub fn chunks(&self) -> u32 {
        chunk_count(self.size)
    }

    /// True for a description a receiver takes.
    pub fn valid(&self) -> bool {
        is_message_id(&self.id)
            && (1..=ATTACHMENT_MAX_BYTES).contains(&self.size)
            && self.sha256.len() == 32
            && self.mime.chars().count() <= MIME_MAX_CHARS
            && self.name.as_ref().is_none_or(|name| name.chars().count() <= NAME_MAX_CHARS)
            && self.waveform.len() <= WAVEFORM_MAX
            && (self.thumbnail.is_empty() || crate::photo::is_image(&self.thumbnail) && self.thumbnail.len() <= THUMBNAIL_MAX_BYTES)
    }
}

impl Chunk {
    pub fn valid(&self) -> bool {
        is_message_id(&self.attachment) && !self.bytes.is_empty() && self.bytes.len() <= CHUNK_BYTES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attachment(size: u64) -> Attachment {
        Attachment {
            id: "Qk3x_9-aZ0bC1dE2fG3hI4".into(),
            kind: AttachmentKind::Image,
            mime: "image/jpeg".into(),
            name: None,
            size,
            sha256: vec![0; 32],
            width: Some(800),
            height: Some(600),
            duration_ms: None,
            waveform: Vec::new(),
            thumbnail: Vec::new(),
        }
    }

    #[test]
    fn attachments_are_bounded_and_counted_in_chunks() {
        assert!(attachment(1).valid() && attachment(ATTACHMENT_MAX_BYTES).valid());
        assert!(!attachment(0).valid() && !attachment(ATTACHMENT_MAX_BYTES + 1).valid());
        assert_eq!((chunk_count(1), chunk_count(CHUNK_BYTES as u64), chunk_count(CHUNK_BYTES as u64 + 1)), (1, 1, 2));
        let thumbnail = Attachment { thumbnail: b"not an image".to_vec(), ..attachment(10) };
        assert!(!thumbnail.valid());
    }
}
