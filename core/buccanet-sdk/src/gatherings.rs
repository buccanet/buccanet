//! Polls and events: a text asks a poll or proposes an event, each person keeps one answer, the
//! latest in the log, and the author closes the poll or changes the event. Answers count like
//! reactions (`changes.rs`), shown at once from the outbox and the same on every device.

use buccanet_protocol::gathering::{EventInfo, EventUpdate, Poll, PollClose, Rsvp, RsvpAnswer, Vote};
use serde::{Deserialize, Serialize};

use crate::changes::Change;
use crate::client::Client;
use crate::composing::Compose;
use crate::error::SdkError;
use crate::events::ChatMessage;
use crate::room_state::RoomState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollOption {
    pub text: String,
    pub votes: u32,
    pub mine: bool,
    /// The names of those who chose it.
    pub voters: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollView {
    pub question: String,
    pub options: Vec<PollOption>,
    pub multiple: bool,
    /// Closed by its author or past its deadline: answers stay readable, voting stops.
    pub closed: bool,
    /// How many persons answered.
    pub voters: u32,
    /// When answers stop, in milliseconds since the epoch, for a poll with a deadline.
    #[serde(default)]
    pub closes_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventView {
    pub info: EventInfo,
    pub going: Vec<String>,
    pub maybe: Vec<String>,
    pub declined: Vec<String>,
    /// This person's answer.
    pub mine: RsvpAnswer,
}

/// One person's answer to a poll or an event: the latest in the log wins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerMark {
    #[serde(default)]
    pub choices: Vec<u32>,
    #[serde(default)]
    pub rsvp: Option<RsvpAnswer>,
    pub seq: u64,
    pub device_id: String,
    #[serde(default)]
    pub own: bool,
}

impl PollView {
    pub fn of(poll: &Poll) -> Self {
        let options =
            poll.options.iter().map(|text| PollOption { text: text.clone(), votes: 0, mine: false, voters: Vec::new() }).collect();
        Self {
            question: poll.question.clone(),
            options,
            multiple: poll.multiple,
            closed: false,
            voters: 0,
            closes_at_ms: poll.closes_at_ms,
        }
    }
}

impl EventView {
    pub fn of(info: &EventInfo) -> Self {
        Self { info: info.clone(), going: Vec::new(), maybe: Vec::new(), declined: Vec::new(), mine: RsvpAnswer::None }
    }
}

impl RoomState {
    /// Counts the answers to a poll or an event into its view.
    pub fn gather(&self, view: &mut ChatMessage, answers: &[AnswerMark], closed: bool) {
        let name = |device_id: &str| self.member(device_id).map_or_else(|| "Former member".to_string(), |member| member.name.clone());
        if let Some(poll) = view.poll.as_mut() {
            poll.closed = closed || poll.closes_at_ms.is_some_and(|end| crate::time::now_ms() >= end);
            poll.voters = answers.iter().filter(|answer| !answer.choices.is_empty()).count() as u32;
            for (index, option) in poll.options.iter_mut().enumerate() {
                let chose: Vec<&AnswerMark> = answers.iter().filter(|answer| answer.choices.contains(&(index as u32))).collect();
                option.votes = chose.len() as u32;
                option.mine = chose.iter().any(|answer| answer.own);
                option.voters = chose.iter().map(|answer| name(&answer.device_id)).collect();
            }
        }
        if let Some(event) = view.event.as_mut() {
            let with =
                |answer: RsvpAnswer| answers.iter().filter(|mark| mark.rsvp == Some(answer)).map(|mark| name(&mark.device_id)).collect();
            (event.going, event.maybe, event.declined) = (with(RsvpAnswer::Going), with(RsvpAnswer::Maybe), with(RsvpAnswer::Declined));
            event.mine = answers.iter().find(|mark| mark.own).and_then(|mark| mark.rsvp).unwrap_or(RsvpAnswer::None);
        }
    }
}

/// An event's start as people read it, in the time zone its author wrote it in, such as
/// `Thu 11 Dec 2026, 18:00 (UTC+02:00)`.
fn readable_start(starts_at: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(starts_at) {
        Ok(at) => format!("{} (UTC{})", at.format("%a %-d %b %Y, %H:%M"), at.format("%:z")),
        Err(_) => starts_at.to_string(),
    }
}

/// True when `choices` answer `poll`: indexes it offers, one at most unless several may be chosen.
pub fn fits_poll(poll: &PollView, choices: &[u32]) -> bool {
    choices.iter().all(|choice| (*choice as usize) < poll.options.len()) && (poll.multiple || choices.len() <= 1)
}

impl Client {
    /// Asks a poll in a room; its question goes as the text for versions without polls.
    pub async fn queue_poll(&self, room_id: &str, question: &str, options: Vec<String>, multiple: bool) -> Result<ChatMessage, SdkError> {
        self.queue_poll_closing(room_id, question, options, multiple, None).await
    }

    /// Asks a poll whose answers stop at `closes_at_ms`, in milliseconds since the epoch.
    pub async fn queue_poll_closing(
        &self,
        room_id: &str,
        question: &str,
        options: Vec<String>,
        multiple: bool,
        closes_at_ms: Option<u64>,
    ) -> Result<ChatMessage, SdkError> {
        let poll = Poll { question: question.to_string(), options, multiple, closes_at_ms };
        if !poll.valid() {
            return Err(SdkError::Invalid("a poll asks a question with 2 to 12 options".into()));
        }
        if closes_at_ms.is_some_and(|end| end <= crate::time::now_ms()) {
            return Err(SdkError::Invalid("a poll's deadline is in the future".into()));
        }
        let text = format!("📊 {question}");
        self.queue_composed(room_id, &text, Compose { poll: Some(poll), ..Compose::default() }).await
    }

    /// Proposes an event in a room; its title and start go as the text for versions without events.
    pub async fn queue_event(&self, room_id: &str, event: EventInfo) -> Result<ChatMessage, SdkError> {
        if !event.valid() {
            return Err(SdkError::Invalid("an event needs a title and a start time".into()));
        }
        let text = format!("📅 {}, {}", event.title, readable_start(&event.starts_at));
        self.queue_composed(room_id, &text, Compose { event: Some(event), ..Compose::default() }).await
    }

    /// Answers a poll with the indexes chosen; none takes the answer back.
    pub async fn vote(&self, room_id: &str, message_id: &str, choices: Vec<u32>) -> Result<ChatMessage, SdkError> {
        let at = Some(crate::time::now_iso());
        self.queue_change(room_id, Change::Vote(Vote { target: message_id.to_string(), choices, at })).await
    }

    /// Gives a poll this person asked a new question, within the edit window; the options stay,
    /// so the answers given still count, and the poll shows as edited.
    pub async fn edit_poll(&self, room_id: &str, message_id: &str, question: &str) -> Result<ChatMessage, SdkError> {
        let edit = buccanet_protocol::mutation::Edit {
            target: message_id.to_string(),
            text: format!("📊 {question}"),
            at: crate::time::now_iso(),
            mentions: Vec::new(),
            question: Some(question.to_string()),
        };
        self.queue_change(room_id, Change::Edit(edit)).await
    }

    /// Closes a poll this person asked; its answers stay readable.
    pub async fn close_poll(&self, room_id: &str, message_id: &str) -> Result<ChatMessage, SdkError> {
        self.queue_change(room_id, Change::PollClose(PollClose { target: message_id.to_string() })).await
    }

    /// Answers an event: going, maybe, declined, or none to take the answer back.
    pub async fn rsvp(&self, room_id: &str, message_id: &str, answer: RsvpAnswer) -> Result<ChatMessage, SdkError> {
        self.queue_change(room_id, Change::Rsvp(Rsvp { target: message_id.to_string(), answer })).await
    }

    /// Changes or cancels an event this person proposed.
    pub async fn update_event(&self, room_id: &str, message_id: &str, event: EventInfo) -> Result<ChatMessage, SdkError> {
        if !event.valid() {
            return Err(SdkError::Invalid("an event needs a title and a start time".into()));
        }
        self.queue_change(room_id, Change::EventUpdate(EventUpdate { target: message_id.to_string(), event })).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_reads_in_the_time_zone_it_was_written_in() {
        assert_eq!(readable_start("2026-12-11T18:00:00+02:00"), "Fri 11 Dec 2026, 18:00 (UTC+02:00)");
        assert_eq!(readable_start("soon"), "soon");
    }
}
