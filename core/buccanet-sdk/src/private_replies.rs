//! Private replies: a member answers a message of a room in its direct chat with the message's
//! author, as in WhatsApp. In an announcement room, where only admins write, it is the one way a
//! member answers, and the answer never reaches the room.
//!
//! The answer quotes the message with its origin, the room it was posted in, so the author's
//! device shows "Replying to <author> · <room title>" and opens that room at the message on a tap.
//! A room's own replies find their message in the room as it is shown (`RoomState::quote`); a
//! private reply's message sits in another room, so the device looks for it there when the reply
//! arrives, and again whenever that room changes: an edit, a deletion, a message deleted for the
//! person or past its time, or the room left.
//!
//! A private reply is a draft quote that carries its origin, and the shape is chosen for that:
//! apps already keep the quote their composer shows in the room's draft and send it with
//! `queue_reply`. `open_private_reply` puts the quote in the direct chat's draft, so the person
//! writes the answer there, and `reply_privately` does the same and sends at once.

use serde::{Deserialize, Serialize};

use crate::client::{Client, Inner};
use crate::composing::quoted;
use crate::error::SdkError;
use crate::events::{ChatMessage, ClientEvent, Quote, QuoteOrigin, RoomInfo};
use crate::room_state::RoomState;

/// A private reply sent: the direct chat it went to, and the text as it waits in the outbox.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateReply {
    pub room: RoomInfo,
    pub message: ChatMessage,
}

/// Who a private reply goes to, and the quote it carries.
pub(crate) struct ReplyTarget {
    pub person_id: String,
    pub quote: Quote,
}

impl Inner {
    /// The person who wrote a message of a room, and the quote a private reply to it carries.
    /// Refused for this person's own message, for an author with no person card, for a blocked
    /// person, for the direct chat with that same person, and for a person with no mailbox when
    /// no direct chat exists yet.
    pub(crate) fn private_reply_target(&self, room_id: &str, message_id: &str) -> Result<ReplyTarget, SdkError> {
        let room = self.room(room_id)?;
        let quote = quoted(room, message_id)?;
        let author = room.messages.iter().find(|message| message.id == message_id).map(|message| message.sender_device_id.as_str());
        let author = author.ok_or_else(|| SdkError::Invalid("the message to answer is not here".into()))?;
        if self.own_devices().contains(author) {
            return Err(SdkError::Invalid("a private reply answers someone else's message".into()));
        }
        let persons = self.known_persons();
        let person_id =
            persons.by_device.get(author).cloned().ok_or_else(|| {
                SdkError::Invalid(format!("{} has no person card yet, so cannot be answered privately", quote.author_name))
            })?;
        if self.state.contacts.blocks(&person_id) {
            return Err(SdkError::Invalid(format!("{} is blocked", quote.author_name)));
        }
        if room.peer.as_deref() == Some(person_id.as_str()) {
            return Err(SdkError::Invalid("this is already the direct chat with that person".into()));
        }
        if self.direct_room_with(&person_id).is_none() {
            self.invitable_card(&person_id)?;
        }
        let origin = QuoteOrigin { room_id: room_id.to_string(), room_title: room.title.clone() };
        Ok(ReplyTarget { person_id, quote: Quote { origin: Some(origin), ..quote } })
    }

    /// The quote of a message of another room that a text in this direct chat answers, when
    /// neither the chat nor its draft holds it: the message must be by the chat's other person.
    /// A reply sent after the app cleared its draft still finds its quote this way.
    pub(crate) fn answered_elsewhere(&self, room_id: &str, message_id: &str) -> Option<Quote> {
        let room = self.state.rooms.get(room_id)?;
        let peer = room.peer.as_deref()?;
        let held_here = room.messages.iter().any(|message| message.id == message_id);
        if held_here || room.draft_reply.as_ref().is_some_and(|quote| quote.id == message_id) {
            return None;
        }
        let others = self.state.rooms.keys().filter(|other| other.as_str() != room_id);
        let mut targets = others.filter_map(|other| self.private_reply_target(other, message_id).ok());
        targets.find(|target| target.person_id == peer).map(|target| target.quote)
    }

    /// A private reply's quote as this device knows its message now, looked for in the room it
    /// names: available while the device holds it there. Any other quote stays as it is.
    pub(crate) fn origin_quote(&self, quote: Quote) -> Quote {
        let Some(origin) = quote.origin.clone() else { return quote };
        match self.state.rooms.get(&origin.room_id) {
            Some(room) => {
                let found = room.quote(Quote { origin: None, ..quote });
                let room_title = room.title.clone().or(origin.room_title);
                Quote { origin: Some(QuoteOrigin { room_id: origin.room_id, room_title }), ..found }
            }
            None => Quote { available: false, origin: Some(origin), ..quote },
        }
    }

    /// Looks again for the messages that private replies in other rooms quote from `origin_room`,
    /// after it changed or this device left it. Returns the replies that now show otherwise.
    pub(crate) fn requote_from(&mut self, origin_room: &str) -> Vec<ClientEvent> {
        self.requote(|holder, origin| holder != origin_room && origin.room_id == origin_room)
    }

    /// Looks for the messages that the private replies of `holder_room` quote, after its history arrived.
    pub(crate) fn requote_in(&mut self, holder_room: &str) -> Vec<ClientEvent> {
        self.requote(|holder, _| holder == holder_room)
    }

    fn requote(&mut self, wanted: impl Fn(&str, &QuoteOrigin) -> bool) -> Vec<ClientEvent> {
        let mut changed = Vec::new();
        for room in self.state.rooms.values() {
            for message in &room.messages {
                let Some(quote) = message.reply_to.as_ref() else { continue };
                if !quote.origin.as_ref().is_some_and(|origin| wanted(&room.room_id, origin)) {
                    continue;
                }
                let fresh = self.origin_quote(quote.clone());
                if &fresh != quote {
                    changed.push((room.room_id.clone(), message.id.clone(), fresh));
                }
            }
        }
        changed
            .into_iter()
            .filter_map(|(room_id, id, quote)| self.state.rooms.get_mut(&room_id).and_then(|room| requoted(room, &id, quote)))
            .collect()
    }
}

/// Keeps a message's fresh quote, and shows the message again.
fn requoted(room: &mut RoomState, id: &str, quote: Quote) -> Option<ClientEvent> {
    room.messages.iter_mut().find(|message| message.id == id)?.reply_to = Some(quote);
    let message = room.messages.iter().find(|message| message.id == id)?;
    Some(ClientEvent::MessageUpdated { message: room.view(message, room.reached()) })
}

impl Client {
    /// Opens the direct chat with the author of a message of a room, or the one this device has,
    /// with the message quoted in its draft and the draft's text kept. The person writes the answer
    /// there and sends it with `queue_reply(direct, text, message_id)`, which takes the draft's quote.
    pub async fn open_private_reply(&self, room_id: &str, message_id: &str) -> Result<RoomInfo, SdkError> {
        let target = self.inner.lock().await.private_reply_target(room_id, message_id)?;
        let direct = self.open_direct(&target.person_id).await?;
        let info = {
            let mut inner = self.inner.lock().await;
            let room = inner.room_mut(&direct.room_id)?;
            room.draft_reply = Some(target.quote);
            let info = room.info();
            self.persist(&inner);
            info
        };
        self.host.on_event(ClientEvent::RoomUpdated { room: info.clone() });
        Ok(info)
    }

    /// Answers a message of a room in the direct chat with its author, quoting it with the room it
    /// was posted in. The text waits in the direct chat's outbox, as `queue_reply` leaves it.
    pub async fn reply_privately(&self, room_id: &str, message_id: &str, text: &str) -> Result<PrivateReply, SdkError> {
        let direct = self.open_private_reply(room_id, message_id).await?.room_id;
        let message = self.queue_reply(&direct, text, message_id).await?;
        Ok(PrivateReply { room: self.room(&direct).await?, message })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commits::tests::device;
    use crate::room_state::tests::room;

    fn held(id: &str, text: &str, own: bool) -> ChatMessage {
        ChatMessage { id: id.into(), room_id: "news".into(), author_name: "Ada".into(), text: text.into(), own, ..ChatMessage::default() }
    }

    fn private_quote(id: &str) -> Quote {
        let origin = QuoteOrigin { room_id: "news".into(), room_title: Some("Old title".into()) };
        Quote::carried(
            Quote { id: id.into(), author_name: "Ada".into(), excerpt: "As sent".into(), origin: Some(origin), ..quote() }.reply_to(),
        )
    }

    fn quote() -> Quote {
        Quote {
            id: String::new(),
            author_name: String::new(),
            excerpt: String::new(),
            available: false,
            deleted: false,
            own: false,
            origin: None,
        }
    }

    #[test]
    fn a_private_reply_carries_its_origin_and_finds_the_message_in_that_room() {
        let carried = private_quote("m1");
        assert_eq!(carried.origin.as_ref().map(|origin| origin.room_id.as_str()), Some("news"));
        assert_eq!(Quote::carried(carried.reply_to()), carried, "the quote survives the wire");
        let mut ada = device("ada");
        let news = RoomState {
            room_id: "news".into(),
            title: Some("News".into()),
            messages: vec![held("m1", "Release on Friday", true)],
            ..room()
        };
        ada.state.rooms.insert("news".into(), news);
        let found = ada.origin_quote(carried.clone());
        assert!(found.available && found.own, "the author holds the message: a tap jumps there");
        assert_eq!((found.excerpt.as_str(), found.origin.unwrap().room_title.as_deref()), ("Release on Friday", Some("News")));
        let unknown = ada.origin_quote(private_quote("m2"));
        assert!(!unknown.available && unknown.excerpt == "As sent", "a message the room does not hold shows as carried");
        ada.state.rooms.get_mut("news").unwrap().marks.hidden.insert("m1".into());
        assert!(!ada.origin_quote(carried.clone()).available, "a message deleted for the person is no jump target");
        ada.state.rooms.remove("news");
        assert!(!ada.origin_quote(carried).available, "nor a message of a room the device left");
    }

    #[test]
    fn a_room_shows_a_private_reply_quote_as_the_device_found_it() {
        let news = RoomState { messages: vec![held("m1", "Here", false)], ..room() };
        let found = Quote { available: true, ..private_quote("m1") };
        assert_eq!(news.quote(found.clone()), found, "the holding room never looks for another room's message");
    }

    #[test]
    fn a_room_change_requotes_the_private_replies_that_quote_it() {
        let mut ada = device("ada");
        ada.state.rooms.insert("news".into(), RoomState { room_id: "news".into(), messages: vec![held("m1", "Friday", true)], ..room() });
        let reply = ChatMessage { id: "r1".into(), reply_to: Some(ada.origin_quote(private_quote("m1"))), ..ChatMessage::default() };
        ada.state.rooms.insert("bob".into(), RoomState { room_id: "bob".into(), messages: vec![reply], ..room() });
        assert!(ada.requote_from("news").is_empty(), "nothing changed");
        ada.state.rooms.get_mut("news").unwrap().messages[0].text = "Saturday".into();
        let events = ada.requote_from("news");
        let [ClientEvent::MessageUpdated { message }] = events.as_slice() else { panic!("one reply shows again: {events:?}") };
        assert_eq!(message.reply_to.as_ref().map(|quote| quote.excerpt.as_str()), Some("Saturday"));
    }
}
