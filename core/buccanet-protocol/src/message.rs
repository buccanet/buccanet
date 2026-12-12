//! A chat message as its sender writes it, and the id that names it in its room.

use serde::{Deserialize, Serialize};

use crate::envelope::Author;
use crate::gathering::{EventInfo, Poll};
use crate::media::Attachment;
use crate::mutation::ReplyTo;

/// Shortest and longest message id a receiver takes.
pub const MESSAGE_ID_MIN_CHARS: usize = 16;
pub const MESSAGE_ID_MAX_CHARS: usize = 64;

/// A text: `id` is drawn by its sender and names it in edits, replies and reactions, `mentions`
/// holds the device ids of the members it names with `@`. Texts from before ids carry none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMessage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub author: Author,
    pub text: String,
    pub at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
    /// The message this text answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<ReplyTo>,
    /// The text was forwarded from another room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub forwarded: bool,
    /// Photos, videos, voice messages or files; `text` is then their caption, and may be empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    /// The text names every member, as `@all`; only a room admin's counts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mentions_all: bool,
    /// A poll the text asks; `text` repeats its question for older clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<Poll>,
    /// An event the text proposes; `text` describes it for older clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<EventInfo>,
    /// A preview of the first link of the text, made by the sender's device, so receivers never
    /// reach the site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<LinkPreview>,
    /// A person's card shared in the room, as its contact link carries it: receivers check it and
    /// may add the person. `text` names the person for older clients.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<crate::person::PersonCard>,
}

/// What a link shows before anyone opens it: its address, the page's title and description, and
/// a thumbnail, a JPEG, PNG or WebP of 8 KB at most.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkPreview {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "crate::b64")]
    pub thumbnail: Vec<u8>,
}

impl LinkPreview {
    /// True for a preview a receiver takes: an http or https address of 2,000 characters at most,
    /// a title of 200, a description of 500, an image thumbnail of 8 KB.
    pub fn valid(&self) -> bool {
        let fits = |text: &Option<String>, max: usize| text.as_ref().is_none_or(|text| text.chars().count() <= max);
        (self.url.starts_with("https://") || self.url.starts_with("http://"))
            && self.url.len() <= 2_000
            && fits(&self.title, 200)
            && fits(&self.description, 500)
            && (self.thumbnail.is_empty()
                || (crate::photo::is_image(&self.thumbnail) && self.thumbnail.len() <= crate::media::THUMBNAIL_MAX_BYTES))
    }
}

/// True for an id a sender may draw: 16 to 64 characters of the URL safe base64 alphabet.
pub fn is_message_id(id: &str) -> bool {
    (MESSAGE_ID_MIN_CHARS..=MESSAGE_ID_MAX_CHARS).contains(&id.len())
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// The id of a text that carries none, or one already taken in its room: its place in the log.
pub fn log_message_id(seq: u64) -> String {
    format!("seq-{seq}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_url_safe_and_bounded_and_never_look_like_a_log_id() {
        assert!(is_message_id("Qk3x_9-aZ0bC1dE2fG3hI4"));
        assert!(!is_message_id("short"));
        assert!(!is_message_id(&"a".repeat(MESSAGE_ID_MAX_CHARS + 1)));
        assert!(!is_message_id("with space in it, sixteen+"));
        assert!(!is_message_id(&log_message_id(7)), "a log id is too short to be drawn");
    }
}
