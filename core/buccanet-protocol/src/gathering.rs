//! Polls and events in a room. A text carries the poll or the event; members answer with `vote`
//! and `rsvp` envelopes, each person keeping one answer, the latest in the log; the author closes
//! a poll with `poll_close` and changes or cancels an event with `event_update`. Older clients
//! skip the answers and show the text.

use serde::{Deserialize, Serialize};

use crate::mutation::check_target;

/// Bounds of a poll.
pub const POLL_OPTIONS_MIN: usize = 2;
pub const POLL_OPTIONS_MAX: usize = 12;
pub(crate) const POLL_TEXT_MAX_CHARS: usize = 300;
const OPTION_MAX_CHARS: usize = 100;
const EVENT_TEXT_MAX_CHARS: usize = 200;
const EVENT_DESCRIPTION_MAX_CHARS: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Poll {
    pub question: String,
    pub options: Vec<String>,
    /// Several answers may be chosen.
    #[serde(default)]
    pub multiple: bool,
    /// When answers stop, in milliseconds since the epoch; none keeps the poll open until its
    /// author closes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closes_at_ms: Option<u64>,
}

/// A member's answer to a poll: the indexes of the options chosen, none to take it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vote {
    pub target: String,
    pub choices: Vec<u32>,
    /// When the member answered (RFC 3339), which a poll with a deadline compares to it, as an
    /// edit's time is compared to its window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollClose {
    pub target: String,
}

/// An event a member proposes: times are RFC 3339 instants, shown in each member's time zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventInfo {
    pub title: String,
    pub starts_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancelled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RsvpAnswer {
    Going,
    Maybe,
    Declined,
    /// Takes an answer back.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rsvp {
    pub target: String,
    pub answer: RsvpAnswer,
}

/// The event's new details, from its author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventUpdate {
    pub target: String,
    pub event: EventInfo,
}

fn fits(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= max
}

/// True for an RFC 3339 instant such as `2026-12-24T19:00:00Z`, read by its shape.
fn instant(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 20 && bytes[4] == b'-' && bytes[7] == b'-' && bytes[10] == b'T' && bytes[13] == b':' && bytes[16] == b':'
}

impl Poll {
    pub fn valid(&self) -> bool {
        fits(&self.question, POLL_TEXT_MAX_CHARS)
            && (POLL_OPTIONS_MIN..=POLL_OPTIONS_MAX).contains(&self.options.len())
            && self.options.iter().all(|option| fits(option, OPTION_MAX_CHARS))
    }
}

impl Vote {
    pub fn valid(&self) -> bool {
        check_target(&self.target)
            && self.choices.len() <= POLL_OPTIONS_MAX
            && self.choices.iter().all(|choice| (*choice as usize) < POLL_OPTIONS_MAX)
    }
}

impl EventInfo {
    pub fn valid(&self) -> bool {
        fits(&self.title, EVENT_TEXT_MAX_CHARS)
            && instant(&self.starts_at)
            && self.ends_at.as_deref().is_none_or(instant)
            && self.location.as_deref().is_none_or(|location| location.chars().count() <= EVENT_TEXT_MAX_CHARS)
            && self.description.as_deref().is_none_or(|description| description.chars().count() <= EVENT_DESCRIPTION_MAX_CHARS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polls_and_events_are_bounded() {
        let poll = Poll { question: "Which day?".into(), options: vec!["Tue".into(), "Wed".into()], multiple: false, closes_at_ms: None };
        assert!(poll.valid());
        assert!(!Poll { options: vec!["Tue".into()], ..poll.clone() }.valid(), "a poll offers two options at least");
        assert!(!Poll { options: vec!["Tue".into(), " ".into()], ..poll }.valid());
        let event = EventInfo {
            title: "Release party".into(),
            starts_at: "2026-12-24T19:00:00Z".into(),
            ends_at: None,
            location: None,
            description: None,
            cancelled: false,
        };
        assert!(event.valid());
        assert!(!EventInfo { starts_at: "tomorrow".into(), ..event }.valid());
        assert!(Vote { target: "seq-3".into(), choices: vec![0, 1], at: None }.valid());
        assert!(!Vote { target: "seq-3".into(), choices: vec![40], at: None }.valid());
    }
}
