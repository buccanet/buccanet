//! What a room's members did to its messages after they were sent, as this device keeps it:
//! reactions and pins, the person's own stars and hidden messages, and changes that arrived before
//! their message. `RoomState::view` puts a message together with all of it and with this person's
//! changes still in the outbox, so every app shows one projection of the same data.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::changes::Change;
use crate::delivery::Reached;
use crate::events::{ChatMessage, Quote, ReactionCount};
use crate::gatherings::AnswerMark;
use crate::room_state::RoomState;
use crate::system::SystemEvent;
use crate::time::now_ms;

/// Changes kept waiting for their message, at most.
const ORPHANS_MAX: usize = 256;

/// One member's reaction to a message: the latest in the log wins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactionMark {
    pub emoji: String,
    pub seq: u64,
    pub device_id: String,
    /// Made by this person.
    #[serde(default)]
    pub own: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinMark {
    pub message_id: String,
    pub until_ms: u64,
    pub seq: u64,
}

/// A change that arrived before its message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Orphan {
    pub seq: u64,
    pub sender: String,
    pub change: Change,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marks {
    /// Message id to the reaction of each person, by person id or device id.
    #[serde(default)]
    pub reactions: BTreeMap<String, BTreeMap<String, ReactionMark>>,
    #[serde(default)]
    pub pins: Vec<PinMark>,
    #[serde(default)]
    pub starred: BTreeSet<String>,
    /// Messages this person deleted for itself.
    #[serde(default)]
    pub hidden: BTreeSet<String>,
    #[serde(default)]
    pub orphans: Vec<Orphan>,
    /// Message id to each person's answer to its poll or event.
    #[serde(default)]
    pub answers: BTreeMap<String, BTreeMap<String, AnswerMark>>,
    /// Polls their authors closed.
    #[serde(default)]
    pub closed: BTreeSet<String>,
}

impl Marks {
    /// Keeps a person's reaction when it is later in the log than the one held; an empty emoji
    /// takes it back.
    pub fn react(&mut self, message_id: &str, person: &str, mark: ReactionMark) {
        let reactions = self.reactions.entry(message_id.to_string()).or_default();
        if reactions.get(person).is_some_and(|held| held.seq >= mark.seq) {
            return;
        }
        if mark.emoji.is_empty() {
            reactions.remove(person);
        } else {
            reactions.insert(person.to_string(), mark);
        }
        if reactions.is_empty() {
            self.reactions.remove(message_id);
        }
    }

    /// Pins or unpins a message when later than the pin held, keeping at most `max` live pins.
    pub fn pin(&mut self, mark: PinMark, max: usize, now: u64) {
        if self.pins.iter().any(|held| held.message_id == mark.message_id && held.seq >= mark.seq) {
            return;
        }
        self.pins.retain(|held| held.message_id != mark.message_id && held.until_ms > now);
        if mark.until_ms > now {
            self.pins.push(mark);
            self.pins.sort_by_key(|pin| pin.seq);
        }
        let excess = self.pins.len().saturating_sub(max);
        self.pins.drain(..excess);
    }

    /// Keeps a person's answer to a poll or event when it is later in the log than the one held.
    pub fn answer(&mut self, message_id: &str, person: &str, mark: AnswerMark) {
        let answers = self.answers.entry(message_id.to_string()).or_default();
        if answers.get(person).is_some_and(|held| held.seq >= mark.seq) {
            return;
        }
        answers.insert(person.to_string(), mark);
    }

    /// Forgets what a deleted message carried.
    pub fn forget(&mut self, message_id: &str) {
        self.reactions.remove(message_id);
        self.answers.remove(message_id);
        self.pins.retain(|pin| pin.message_id != message_id);
    }

    pub fn keep_orphan(&mut self, orphan: Orphan) {
        self.orphans.push(orphan);
        let excess = self.orphans.len().saturating_sub(ORPHANS_MAX);
        self.orphans.drain(..excess);
    }

    pub fn take_orphans(&mut self, message_id: &str) -> Vec<Orphan> {
        let (taken, kept) = std::mem::take(&mut self.orphans).into_iter().partition(|orphan| orphan.change.target() == message_id);
        self.orphans = kept;
        taken
    }

    /// The live pins, oldest first.
    pub fn live_pins(&self, now: u64) -> impl Iterator<Item = &PinMark> {
        self.pins.iter().filter(move |pin| pin.until_ms > now)
    }
}

/// The reactions to one message by emoji, in the order each emoji first appeared in the log.
pub fn counts(reactions: impl Iterator<Item = ReactionMark>) -> Vec<ReactionCount> {
    let mut marks: Vec<ReactionMark> = reactions.collect();
    marks.sort_by_key(|mark| mark.seq);
    let mut counts: Vec<ReactionCount> = Vec::new();
    for mark in marks {
        match counts.iter_mut().find(|count| count.emoji == mark.emoji) {
            Some(count) => (count.count, count.mine) = (count.count + 1, count.mine || mark.own),
            None => counts.push(ReactionCount { emoji: mark.emoji, count: 1, mine: mark.own }),
        }
    }
    counts
}

impl RoomState {
    /// A message as apps show it: how far it got, its reactions, pin and star, the message it
    /// answers as this device knows it now, and this person's changes still in the outbox.
    pub fn view(&self, message: &ChatMessage, reached: Option<Reached>) -> ChatMessage {
        let mut view = self.with_delivery(message, reached);
        let pending: Vec<&Change> =
            self.changes.iter().map(|outgoing| &outgoing.change).filter(|change| change.target() == view.id).collect();
        let mut reactions: Vec<ReactionMark> =
            self.marks.reactions.get(&view.id).map(|by| by.values().cloned().collect()).unwrap_or_default();
        let mut answers: Vec<AnswerMark> = self.marks.answers.get(&view.id).map(|by| by.values().cloned().collect()).unwrap_or_default();
        let mut closed = self.marks.closed.contains(&view.id);
        let now = now_ms();
        view.pinned = self.marks.live_pins(now).any(|pin| pin.message_id == view.id);
        for change in pending {
            overlay(&mut view, &mut reactions, change, now);
            closed |= matches!(change, Change::PollClose(_));
            overlay_answer(&mut answers, change);
        }
        self.gather(&mut view, &answers, closed);
        view.reactions = if view.deleted { Vec::new() } else { counts(reactions.into_iter()) };
        let plain = view.attachments.is_empty() && view.poll.is_none() && view.event.is_none() && view.system.is_none();
        view.large_emoji = if plain && !view.deleted { crate::emoji::emoji_only(&view.text) } else { 0 };
        view.starred = self.marks.starred.contains(&view.id);
        view.reply_to = view.reply_to.take().map(|quote| self.quote(quote));
        view.system = view.system.take().map(|event| self.named(event));
        view.attachments =
            if view.deleted { Vec::new() } else { view.attachments.iter().map(|attachment| self.media.view(attachment)).collect() };
        view
    }

    /// What happened, with each member named as the room knows it now: a note written when a
    /// member joined, before its profile arrived, still names it once the profile is in.
    fn named(&self, event: SystemEvent) -> SystemEvent {
        let current = |device_id: &str, name: String| self.member(device_id).map_or(name, |member| member.name.clone());
        match event {
            SystemEvent::MemberJoined { name, device_id } => SystemEvent::MemberJoined { name: current(&device_id, name), device_id },
            SystemEvent::AdminAdded { name, device_id } => SystemEvent::AdminAdded { name: current(&device_id, name), device_id },
            SystemEvent::AdminRemoved { name, device_id } => SystemEvent::AdminRemoved { name: current(&device_id, name), device_id },
            other => other,
        }
    }

    /// A quote as this device knows its message now: edited, deleted, or as the reply carried it.
    /// A private reply's quote names a message of another room, which the device looked for there
    /// (`private_replies.rs`), so it stays as it is.
    pub(crate) fn quote(&self, quote: Quote) -> Quote {
        if quote.origin.is_some() {
            return quote;
        }
        match self.messages.iter().find(|message| message.id == quote.id) {
            Some(held) => Quote {
                id: quote.id,
                author_name: held.author_name.clone(),
                excerpt: held.excerpt(),
                available: !self.marks.hidden.contains(&held.id),
                deleted: held.deleted,
                own: held.own,
                origin: None,
            },
            None => Quote { available: self.holds_cold(&quote.id) && !self.marks.hidden.contains(&quote.id), ..quote },
        }
    }

    /// True for a message apps list: not deleted for this person, and not past its time in a
    /// room where messages disappear.
    pub fn shows(&self, message: &ChatMessage, now: u64) -> bool {
        !self.marks.hidden.contains(&message.id) && message.expires_at_ms.is_none_or(|at| at > now)
    }

    /// The messages of the saved state that apps list.
    pub fn visible(&self) -> impl DoubleEndedIterator<Item = &ChatMessage> {
        let now = now_ms();
        self.messages.iter().filter(move |message| self.shows(message, now))
    }
}

/// Shows a change of this person that waits in the outbox, as the relay will most likely take it.
fn overlay(view: &mut ChatMessage, reactions: &mut Vec<ReactionMark>, change: &Change, now: u64) {
    match change {
        Change::Edit(edit) => {
            if let (Some(poll), Some(question)) = (view.poll.as_mut(), &edit.question) {
                poll.question = question.clone();
            }
            (view.text, view.edited_at) = (edit.text.clone(), Some(edit.at.clone()));
        }
        Change::Deletion(_) => (view.text, view.deleted) = (String::new(), true),
        Change::Reaction(reaction) => {
            reactions.retain(|mark| !mark.own);
            if !reaction.emoji.is_empty() {
                reactions.push(ReactionMark { emoji: reaction.emoji.clone(), seq: u64::MAX, device_id: String::new(), own: true });
            }
        }
        Change::Pin(pin) => view.pinned = pin.until_ms > now,
        Change::EventUpdate(update) => {
            if let Some(event) = view.event.as_mut() {
                event.info = update.event.clone();
            }
        }
        Change::Vote(_) | Change::PollClose(_) | Change::Rsvp(_) => {}
    }
}

/// Shows this person's answer that waits in the outbox in place of the one held.
fn overlay_answer(answers: &mut Vec<AnswerMark>, change: &Change) {
    let mine = match change {
        Change::Vote(vote) => AnswerMark { choices: vote.choices.clone(), rsvp: None, seq: u64::MAX, device_id: String::new(), own: true },
        Change::Rsvp(rsvp) => {
            AnswerMark { choices: Vec::new(), rsvp: Some(rsvp.answer), seq: u64::MAX, device_id: String::new(), own: true }
        }
        _ => return,
    };
    answers.retain(|answer| !answer.own);
    answers.push(mine);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(emoji: &str, seq: u64, own: bool) -> ReactionMark {
        ReactionMark { emoji: emoji.into(), seq, device_id: "d".into(), own }
    }

    #[test]
    fn a_person_keeps_one_reaction_and_the_latest_wins() {
        let mut marks = Marks::default();
        marks.react("m", "ada", mark("👍", 5, false));
        marks.react("m", "ada", mark("❤️", 4, false));
        assert_eq!(marks.reactions["m"]["ada"].emoji, "👍", "an earlier reaction arriving late changes nothing");
        marks.react("m", "ada", mark("❤️", 6, false));
        marks.react("m", "bob", mark("❤️", 7, true));
        let counted = counts(marks.reactions["m"].values().cloned());
        assert_eq!(counted, vec![ReactionCount { emoji: "❤️".into(), count: 2, mine: true }]);
        marks.react("m", "ada", mark("", 8, false));
        marks.react("m", "bob", mark("", 9, true));
        assert!(!marks.reactions.contains_key("m"), "the last reaction taken back leaves nothing");
    }

    #[test]
    fn emoji_keep_the_order_they_first_appeared_in() {
        let counted = counts([mark("😂", 3, false), mark("👍", 1, false), mark("😂", 2, false)].into_iter());
        assert_eq!(counted.iter().map(|count| (count.emoji.as_str(), count.count)).collect::<Vec<_>>(), [("👍", 1), ("😂", 2)]);
    }

    #[test]
    fn pins_expire_keep_a_ceiling_and_a_later_unpin_wins() {
        let mut marks = Marks::default();
        for (seq, id) in [(1, "a"), (2, "b"), (3, "c"), (4, "d")] {
            marks.pin(PinMark { message_id: id.into(), until_ms: 1_000, seq }, 3, 10);
        }
        assert_eq!(marks.live_pins(10).map(|pin| pin.message_id.as_str()).collect::<Vec<_>>(), ["b", "c", "d"]);
        marks.pin(PinMark { message_id: "c".into(), until_ms: 0, seq: 5 }, 3, 10);
        assert_eq!(marks.live_pins(10).count(), 2);
        assert_eq!(marks.live_pins(2_000).count(), 0, "a pin ends by itself");
    }
}
