//! Changes to a message after it was sent: an edit or a deletion by its author's person, a
//! deletion or a pin by a room admin, a reaction by any member. The same rules take a change from
//! another member, from another device of this person, and from this device once the relay took
//! it, so every device of the room ends with the same messages. A change that arrives before its
//! message waits for it.

use buccanet_protocol::envelope::Envelope;
use buccanet_protocol::gathering::{EventUpdate, PollClose, Rsvp, Vote};
use buccanet_protocol::kind::RoomKind;
use buccanet_protocol::mutation::{DELETE_WINDOW_MS, Deletion, EDIT_WINDOW_MS, Edit, PIN_MAX_MS, PINS_MAX, Pin, Reaction, WINDOW_GRACE_MS};
use serde::{Deserialize, Serialize};

use crate::client::Inner;
use crate::events::{ChatMessage, ClientEvent};
use crate::gatherings::{AnswerMark, fits_poll};
use crate::marks::{Orphan, PinMark, ReactionMark};
use crate::processing::Outcome;
use crate::room_state::RoomState;
use crate::time::now_ms;

/// A change to a message, as it travels and as it waits in the outbox.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Change {
    Edit(Edit),
    Deletion(Deletion),
    Reaction(Reaction),
    Pin(Pin),
    Vote(Vote),
    PollClose(PollClose),
    Rsvp(Rsvp),
    EventUpdate(EventUpdate),
}

impl Change {
    pub fn from_envelope(envelope: Envelope) -> Option<Change> {
        match envelope {
            Envelope::Edit(edit) => Some(Change::Edit(edit)),
            Envelope::Deletion(deletion) => Some(Change::Deletion(deletion)),
            Envelope::Reaction(reaction) => Some(Change::Reaction(reaction)),
            Envelope::Pin(pin) => Some(Change::Pin(pin)),
            Envelope::Vote(vote) => Some(Change::Vote(vote)),
            Envelope::PollClose(close) => Some(Change::PollClose(close)),
            Envelope::Rsvp(rsvp) => Some(Change::Rsvp(rsvp)),
            Envelope::EventUpdate(update) => Some(Change::EventUpdate(update)),
            _ => None,
        }
    }

    pub fn envelope(&self) -> Envelope {
        match self.clone() {
            Change::Edit(edit) => Envelope::Edit(edit),
            Change::Deletion(deletion) => Envelope::Deletion(deletion),
            Change::Reaction(reaction) => Envelope::Reaction(reaction),
            Change::Pin(pin) => Envelope::Pin(pin),
            Change::Vote(vote) => Envelope::Vote(vote),
            Change::PollClose(close) => Envelope::PollClose(close),
            Change::Rsvp(rsvp) => Envelope::Rsvp(rsvp),
            Change::EventUpdate(update) => Envelope::EventUpdate(update),
        }
    }

    pub fn target(&self) -> &str {
        match self {
            Change::Edit(edit) => &edit.target,
            Change::Deletion(deletion) => &deletion.target,
            Change::Reaction(reaction) => &reaction.target,
            Change::Pin(pin) => &pin.target,
            Change::Vote(vote) => &vote.target,
            Change::PollClose(close) => &close.target,
            Change::Rsvp(rsvp) => &rsvp.target,
            Change::EventUpdate(update) => &update.target,
        }
    }

    /// The change's name, as `ChangeRefused` gives it.
    pub fn name(&self) -> &'static str {
        match self {
            Change::Edit(_) => "edit",
            Change::Deletion(_) => "deletion",
            Change::Reaction(_) => "reaction",
            Change::Pin(_) => "pin",
            Change::Vote(_) => "vote",
            Change::PollClose(_) => "poll close",
            Change::Rsvp(_) => "answer",
            Change::EventUpdate(_) => "event change",
        }
    }
}

/// Milliseconds since the epoch of an RFC 3339 time, if it reads.
pub fn time_ms(at: &str) -> Option<u64> {
    chrono::DateTime::parse_from_rfc3339(at).ok().map(|at| at.timestamp_millis().max(0) as u64)
}

/// True when `later` came at most `window` after `earlier`, with a grace for clocks apart.
pub fn within_window(earlier: &str, later: &str, window: u64) -> bool {
    match (time_ms(earlier), time_ms(later)) {
        (Some(earlier), Some(later)) => later <= earlier + window + WINDOW_GRACE_MS,
        _ => false,
    }
}

/// Who sent a change, as the rules need it.
pub struct Sender {
    pub device_id: String,
    /// The sender's person, or its device when no card is known.
    pub key: String,
    /// A device of this person.
    pub own: bool,
}

/// What the rules decide of a change to `target` in `room`.
pub fn allowed(room: &RoomState, target: &ChatMessage, sender: &Sender, author_key: &str, change: &Change) -> bool {
    let author = sender.key == author_key;
    let moderator = room.is_admin(&sender.device_id) || matches!(room.kind, Some(RoomKind::Direct { .. }));
    match change {
        _ if target.deleted || target.unreadable => false,
        Change::Edit(edit) => {
            let fits = edit.question.is_none() || target.poll.is_some();
            author && fits && !target.shared && within_window(&target.at, &edit.at, EDIT_WINDOW_MS)
        }
        Change::Deletion(deletion) => (author && within_window(&target.at, &deletion.at, DELETE_WINDOW_MS)) || moderator,
        Change::Reaction(_) => room.member(&sender.device_id).is_some(),
        Change::Pin(_) => moderator,
        Change::Vote(vote) => {
            let before_deadline = target
                .poll
                .as_ref()
                .and_then(|poll| poll.closes_at_ms)
                .is_none_or(|end| vote.at.as_deref().and_then(time_ms).is_some_and(|at| at < end));
            let open = !room.marks.closed.contains(&target.id) && before_deadline;
            room.member(&sender.device_id).is_some() && open && target.poll.as_ref().is_some_and(|poll| fits_poll(poll, &vote.choices))
        }
        Change::PollClose(_) => author && target.poll.is_some(),
        Change::Rsvp(_) => room.member(&sender.device_id).is_some() && target.event.is_some(),
        Change::EventUpdate(_) => author && target.event.is_some(),
    }
}

impl RoomState {
    /// Applies a change the rules allowed to its message, which the room holds.
    pub fn apply(&mut self, seq: u64, sender: &Sender, change: Change) {
        let now = now_ms();
        let target = change.target().to_string();
        match change {
            Change::Edit(edit) => {
                let mentions: Vec<String> = edit.mentions.into_iter().filter(|id| self.member(id).is_some()).collect();
                if let Some(message) = self.message_mut(&target) {
                    if let (Some(poll), Some(question)) = (message.poll.as_mut(), edit.question) {
                        poll.question = question;
                    }
                    (message.text, message.mentions, message.edited_at) = (edit.text, mentions, Some(edit.at));
                }
            }
            Change::Deletion(_) => self.delete_content(&target),
            Change::Reaction(reaction) => {
                let mark = ReactionMark { emoji: reaction.emoji, seq, device_id: sender.device_id.clone(), own: sender.own };
                self.marks.react(&target, &sender.key, mark);
            }
            Change::Pin(pin) => {
                let until_ms = if pin.until_ms == 0 { 0 } else { pin.until_ms.min(now + PIN_MAX_MS) };
                self.marks.pin(PinMark { message_id: target, until_ms, seq }, PINS_MAX, now);
            }
            Change::Vote(vote) => {
                let mark = AnswerMark { choices: vote.choices, rsvp: None, seq, device_id: sender.device_id.clone(), own: sender.own };
                self.marks.answer(&target, &sender.key, mark);
            }
            Change::Rsvp(rsvp) => {
                let mark =
                    AnswerMark { choices: Vec::new(), rsvp: Some(rsvp.answer), seq, device_id: sender.device_id.clone(), own: sender.own };
                self.marks.answer(&target, &sender.key, mark);
            }
            Change::PollClose(_) => {
                self.marks.closed.insert(target);
            }
            Change::EventUpdate(update) => {
                if let Some(event) = self.message_mut(&target).and_then(|message| message.event.as_mut()) {
                    event.info = update.event;
                }
            }
        }
    }

    fn message_mut(&mut self, id: &str) -> Option<&mut ChatMessage> {
        self.messages.iter_mut().find(|message| message.id == id)
    }

    /// Deletes a message's content for everyone: its text, mentions, quote, reactions and pin.
    fn delete_content(&mut self, id: &str) {
        if let Some(message) = self.message_mut(id) {
            (message.text, message.deleted) = (String::new(), true);
            message.attachments.clear();
            (message.mentions, message.reply_to, message.edited_at) = (Vec::new(), None, None);
        }
        self.marks.forget(id);
    }
}

impl Inner {
    /// Who sent a change, as the rules of `changes` read it.
    pub(crate) fn sender(&self, device_id: &str) -> Sender {
        let persons = self.known_persons();
        let key = persons.by_device.get(device_id).cloned().unwrap_or_else(|| device_id.to_string());
        Sender { device_id: device_id.to_string(), key, own: persons.own.contains(device_id) }
    }

    /// Takes a change from the room's log, or from this device once the relay took it. A change
    /// to a message the room does not hold yet waits for it.
    pub(crate) fn on_change(&mut self, room_id: &str, seq: u64, sender_device: &str, change: Change) -> Outcome {
        let sender = self.sender(sender_device);
        let Some(room) = self.state.rooms.get(room_id) else { return Outcome::default() };
        let Some(target) = room.messages.iter().find(|message| message.id == change.target()) else {
            let orphan = Orphan { seq, sender: sender_device.to_string(), change };
            if let Some(room) = self.state.rooms.get_mut(room_id) {
                room.marks.keep_orphan(orphan);
            }
            return Outcome::default();
        };
        let author_key = self.sender(&target.sender_device_id).key;
        if !allowed(room, target, &sender, &author_key, &change) {
            return Outcome::default();
        }
        let id = change.target().to_string();
        let notice = reaction_notice(room, target, &sender, &change).filter(|_| self.state.prefs.notification_defaults().reactions);
        let forget: Vec<String> = match change {
            Change::Deletion(_) => target.attachments.iter().map(|attachment| attachment.id.clone()).collect(),
            _ => Vec::new(),
        };
        let requotes = matches!(change, Change::Edit(_) | Change::Deletion(_));
        let Some(room) = self.state.rooms.get_mut(room_id) else { return Outcome::default() };
        room.apply(seq, &sender, change);
        for attachment in &forget {
            room.media.transfers.remove(attachment);
        }
        let mut outcome = updated(room, &id);
        if requotes {
            outcome.events.extend(replies_to(room, &id));
        }
        outcome.events.extend(notice);
        if !forget.is_empty() {
            outcome.actions.push(crate::processing::Action::ForgetMedia { ids: forget });
        }
        if requotes {
            outcome.events.extend(self.requote_from(room_id));
        }
        outcome
    }

    /// Applies the changes that waited for a message that just arrived.
    pub(crate) fn adopt_orphans(&mut self, room_id: &str, message_id: &str) -> Outcome {
        let orphans = match self.state.rooms.get_mut(room_id) {
            Some(room) => room.marks.take_orphans(message_id),
            None => return Outcome::default(),
        };
        let mut outcome = Outcome::default();
        for orphan in orphans {
            let applied = self.on_change(room_id, orphan.seq, &orphan.sender, orphan.change);
            outcome.events.extend(applied.events);
        }
        outcome
    }
}

/// What tells the person that another member reacted to one of its messages, when the room
/// notifies it and the member is not silenced there.
fn reaction_notice(room: &RoomState, target: &ChatMessage, sender: &Sender, change: &Change) -> Option<ClientEvent> {
    let Change::Reaction(reaction) = change else { return None };
    let member = room.member(&sender.device_id)?;
    // A reaction is no mention: a room set to mentions only or off stays quiet.
    use buccanet_protocol::wake::NotificationLevel::{Mentions, Off};
    let quiet = matches!(room.notifications, Off | Mentions) || room.is_silenced(member);
    if !target.own || sender.own || reaction.emoji.is_empty() || quiet {
        return None;
    }
    Some(ClientEvent::ReactionReceived {
        room_id: room.room_id.clone(),
        message_id: target.id.clone(),
        emoji: reaction.emoji.clone(),
        name: member.name.clone(),
        excerpt: target.excerpt(),
    })
}

/// The event that shows a message as it now is.
pub fn updated(room: &RoomState, id: &str) -> Outcome {
    match room.messages.iter().find(|message| message.id == id) {
        Some(message) => Outcome::event(ClientEvent::MessageUpdated { message: room.view(message, room.reached()) }),
        None => Outcome::default(),
    }
}

/// The replies this device holds that quote a message just edited or deleted, as they now show
/// it, so apps redraw their quote.
fn replies_to(room: &RoomState, id: &str) -> Vec<ClientEvent> {
    let reached = room.reached();
    let quoting = room.messages.iter().filter(|message| message.reply_to.as_ref().is_some_and(|quote| quote.id == id));
    quoting.map(|message| ClientEvent::MessageUpdated { message: room.view(message, reached) }).collect()
}
