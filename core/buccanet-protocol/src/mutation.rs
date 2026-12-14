//! What changes a message after it was sent: its author edits it or deletes it for everyone, a
//! member reacts to it, an admin pins it. Each names its target by message id, and receivers
//! decide from the MLS sender alone whether it counts. Older clients skip them as unknown types.

use serde::{Deserialize, Serialize};

use crate::envelope::TEXT_MAX_CHARS;
use crate::message::is_message_id;

/// How long after writing a text its author may edit it, in milliseconds.
pub const EDIT_WINDOW_MS: u64 = 15 * 60 * 1000;
/// How long after writing a message its author may delete it for everyone, in milliseconds.
pub const DELETE_WINDOW_MS: u64 = 2 * 24 * 60 * 60 * 1000;
/// Receivers allow this much more than a window, for clocks a little apart.
pub const WINDOW_GRACE_MS: u64 = 60 * 1000;
/// Longest reaction, in bytes: one emoji, joiners and modifiers included.
pub const REACTION_MAX_BYTES: usize = 32;
/// Longest pin, and the most messages a room keeps pinned.
pub const PIN_MAX_MS: u64 = 30 * 24 * 60 * 60 * 1000;
pub const PINS_MAX: usize = 3;
/// Longest excerpt a reply carries of the message it answers.
pub const EXCERPT_MAX_CHARS: usize = 200;

/// A new text for a message of the sender's person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    pub target: String,
    pub text: String,
    pub at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
    /// A poll's new question; `text` then carries it for versions without polls. The options stay
    /// as they were, so the answers given still count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
}

/// Deletes a message for every member: by its author's person, or by a room admin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deletion {
    pub target: String,
    pub at: String,
}

/// The sender's reaction to a message: an emoji, or empty to take it back. Each person keeps
/// one reaction per message, the latest in the room's log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reaction {
    pub target: String,
    pub emoji: String,
}

/// Pins a message for every member until `untilMs`, or unpins it when `untilMs` is 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub target: String,
    pub until_ms: u64,
}

/// Longest room id a private reply names.
pub const ORIGIN_ROOM_ID_MAX_CHARS: usize = 100;

/// What a reply carries of the message it answers, for members who do not hold it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyTo {
    pub id: String,
    pub author_name: String,
    pub excerpt: String,
    /// The room the answered message was posted in, for a private reply: an answer sent in a
    /// direct chat to a message of another room. Older clients ignore it and show a plain quote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ReplyOrigin>,
}

/// The room of the message a private reply answers, as the replier knew it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyOrigin {
    pub room_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_title: Option<String>,
}

/// True for a reaction a receiver takes: empty to take one back, else a short run of
/// characters that are neither letters, digits, spaces nor controls.
pub fn is_reaction(emoji: &str) -> bool {
    emoji.is_empty()
        || (emoji.len() <= REACTION_MAX_BYTES && emoji.chars().all(|c| !c.is_ascii_alphanumeric() && !c.is_whitespace() && !c.is_control()))
}

/// The excerpt a reply carries: the start of the text on one line, at most `EXCERPT_MAX_CHARS`.
pub fn excerpt(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(EXCERPT_MAX_CHARS).collect()
}

pub(crate) fn check_target(target: &str) -> bool {
    is_message_id(target) || target.strip_prefix("seq-").is_some_and(|seq| seq.parse::<u64>().is_ok())
}

impl Edit {
    pub(crate) fn valid(&self) -> bool {
        let question = self
            .question
            .as_ref()
            .is_none_or(|question| !question.trim().is_empty() && question.chars().count() <= crate::gathering::POLL_TEXT_MAX_CHARS);
        check_target(&self.target) && self.text.chars().count() <= TEXT_MAX_CHARS && !self.text.trim().is_empty() && question
    }
}

impl ReplyTo {
    pub(crate) fn valid(&self) -> bool {
        let origin = self.origin.as_ref().is_none_or(|origin| {
            let title = origin.room_title.as_ref().is_none_or(|title| title.chars().count() <= crate::envelope::TITLE_MAX_CHARS);
            !origin.room_id.is_empty() && origin.room_id.chars().count() <= ORIGIN_ROOM_ID_MAX_CHARS && title
        });
        check_target(&self.id) && self.excerpt.chars().count() <= EXCERPT_MAX_CHARS && self.author_name.chars().count() <= 64 && origin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reactions_are_emoji_or_empty() {
        for emoji in ["", "👍", "❤️", "👩🏽‍💻", "🇫🇷"] {
            assert!(is_reaction(emoji), "{emoji} is a reaction");
        }
        for text in ["ok", "a b", "\n", &"👍".repeat(9)] {
            assert!(!is_reaction(text), "{text} is no reaction");
        }
    }

    #[test]
    fn an_excerpt_is_one_short_line() {
        assert_eq!(excerpt("Hello\n  world"), "Hello world");
        assert_eq!(excerpt(&"é".repeat(500)).chars().count(), EXCERPT_MAX_CHARS);
    }

    #[test]
    fn targets_are_drawn_ids_or_log_ids() {
        assert!(check_target("Qk3x_9-aZ0bC1dE2fG3hI4") && check_target("seq-12"));
        assert!(!check_target("seq-x") && !check_target("nope"));
    }
}
