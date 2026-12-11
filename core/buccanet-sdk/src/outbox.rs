//! The outbox: what the person wrote and the relay has not taken yet. A message shows at once
//! with its own id, is saved before anything goes out so a closed app loses nothing, keeps its id
//! across retries and restarts so the relay never takes it twice, and leaves in the order it was
//! written.

use buccanet_protocol::api::Accepted;
use buccanet_protocol::envelope::{Author, Envelope};
use buccanet_protocol::media::Attachment;
use buccanet_protocol::message::TextMessage;
use buccanet_protocol::mutation::ReplyTo;
use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::error::SdkError;
use crate::events::{ChatMessage, ClientEvent, Delivery, Quote};
use crate::media::{AttachmentView, Transfer, TransferState};
use crate::mentions::mentioned;
use crate::messaging::check_sendable;
use crate::time::{now_iso, now_ms};

/// What a new text carries besides its words.
#[derive(Debug, Clone, Default)]
pub struct Compose {
    /// The id of the message it answers.
    pub reply_to: Option<String>,
    pub forwarded: bool,
    /// Attachments already in the media store.
    pub attachments: Vec<Attachment>,
}

/// The first retry after a passing failure, doubled after each one up to the longest.
const RETRY_FIRST_MS: u64 = 2_000;
const RETRY_LONGEST_MS: u64 = 300_000;

/// A message in the outbox: as the person will see it once sent, and how its sending goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outgoing {
    pub message: ChatMessage,
    /// The descriptions of the message's attachments, as they travel.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
    /// Passing failures so far, and when the next attempt may start, in ms since the epoch.
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub retry_at_ms: u64,
}

impl Outgoing {
    fn failed(&self) -> bool {
        self.message.failure.is_some()
    }

    fn text(&self) -> Envelope {
        let message = &self.message;
        let reply_to = message.reply_to.as_ref().map(|quote| ReplyTo {
            id: quote.id.clone(),
            author_name: quote.author_name.clone(),
            excerpt: quote.excerpt.clone(),
        });
        Envelope::Text(TextMessage {
            id: Some(message.id.clone()),
            author: Author { name: message.author_name.clone(), kind: message.author_kind },
            text: message.text.clone(),
            at: message.at.clone(),
            mentions: message.mentions.clone(),
            reply_to,
            forwarded: message.forwarded,
            attachments: self.attachments.clone(),
        })
    }
}

/// A new message id: 16 random bytes in unpadded URL safe base64.
pub fn new_message_id() -> String {
    let bytes: [u8; 16] = rand::thread_rng().r#gen();
    buccanet_protocol::b64::encode(&bytes)
}

/// The wait before the next attempt, drawn between half and all of the doubled delay so devices
/// that lost the relay together do not come back together.
pub(crate) fn retry_delay(attempts: u32) -> u64 {
    let full = RETRY_FIRST_MS.saturating_mul(1 << attempts.min(8)).min(RETRY_LONGEST_MS);
    rand::thread_rng().gen_range(full / 2..=full)
}

/// True for a failure that passes by itself: the relay out of reach or busy, the device paced.
/// Anything else is a refusal the person has to look at.
pub(crate) fn passing(error: &SdkError) -> bool {
    match error {
        SdkError::Network(_) | SdkError::Edge { .. } | SdkError::Paced(_) => true,
        SdkError::Relay { status, .. } => *status >= 500 || matches!(status, 401 | 409 | 429),
        _ => false,
    }
}

impl Client {
    /// Puts a text in the room's outbox and returns it at once as pending. The open stream sends
    /// it; `Outgoing` events tell the app when the relay took it or refused it.
    pub async fn queue_text(&self, room_id: &str, text: &str) -> Result<ChatMessage, SdkError> {
        self.queue_composed(room_id, text, Compose::default()).await
    }

    /// Puts a text that answers `reply_to`, a message of the room, in the outbox.
    pub async fn queue_reply(&self, room_id: &str, text: &str, reply_to: &str) -> Result<ChatMessage, SdkError> {
        self.queue_composed(room_id, text, Compose { reply_to: Some(reply_to.to_string()), ..Compose::default() }).await
    }

    pub(crate) async fn queue_composed(&self, room_id: &str, text: &str, compose: Compose) -> Result<ChatMessage, SdkError> {
        let message = self.outgoing(room_id, text, compose).await?;
        self.live.lock().expect("the live state lock").poke_outbox();
        Ok(message)
    }

    /// Saves a new outgoing text and returns it.
    async fn outgoing(&self, room_id: &str, text: &str, compose: Compose) -> Result<ChatMessage, SdkError> {
        check_sendable(self.kind(), text, !compose.attachments.is_empty())?;
        let mut inner = self.inner.lock().await;
        let me = inner.me();
        let device_id = self.device_id();
        let room = inner.room_mut(room_id)?;
        if me.kind == buccanet_protocol::api::DeviceKind::Agent && !room.agent_may_send() {
            return Err(SdkError::AgentBurst);
        }
        let reply_to = compose.reply_to.as_deref().map(|id| quoted(room, id)).transpose()?;
        let message = ChatMessage {
            room_id: room_id.to_string(),
            id: new_message_id(),
            seq: 0,
            mentions: mentioned(text, &room.members, &device_id),
            sender_device_id: device_id,
            author_name: me.name,
            author_kind: me.kind,
            text: text.to_string(),
            at: now_iso(),
            own: true,
            shared: false,
            unreadable: false,
            delivery: Some(Delivery::Pending),
            reply_to,
            forwarded: compose.forwarded,
            attachments: compose.attachments.iter().map(|attachment| AttachmentView::of(attachment, TransferState::Uploading)).collect(),
            ..ChatMessage::default()
        };
        for attachment in &compose.attachments {
            room.media.transfers.insert(attachment.id.clone(), uploading(&message, attachment));
        }
        room.outbox.push(Outgoing { message: message.clone(), attachments: compose.attachments, attempts: 0, retry_at_ms: 0 });
        room.draft = None;
        self.persist(&inner);
        Ok(message)
    }

    /// Encrypts and posts a text, and returns it once the relay took it. For agents and the
    /// command line, which wait for the answer: a text the relay did not take leaves the outbox.
    pub async fn send_text(&self, room_id: &str, text: &str) -> Result<ChatMessage, SdkError> {
        let message = self.outgoing(room_id, text, Compose::default()).await?;
        let _sending = self.outbox_lock.lock().await;
        let outgoing = Outgoing { message: message.clone(), attachments: Vec::new(), attempts: 0, retry_at_ms: 0 };
        let posted = self.post_outgoing(room_id, &outgoing).await;
        if posted.is_err() {
            self.discard_message(room_id, &message.id).await?;
        }
        posted
    }

    /// The pending and failed messages of a room, in the order they were written.
    pub async fn outbox(&self, room_id: &str) -> Result<Vec<ChatMessage>, SdkError> {
        Ok(self.inner.lock().await.room(room_id)?.outbox.iter().map(|outgoing| outgoing.message.clone()).collect())
    }

    /// Sends every outbox message that is due, room by room, in order. A passing failure leaves
    /// the rest of its room for later; a refusal marks the message failed and moves on.
    pub async fn flush_outbox(&self) {
        let _sending = self.outbox_lock.lock().await;
        let rooms: Vec<String> =
            self.inner.lock().await.state.rooms.values().filter(|room| room.has_outgoing()).map(|room| room.room_id.clone()).collect();
        for room_id in rooms {
            if self.flush_texts(&room_id).await && self.flush_uploads(&room_id).await {
                self.flush_changes(&room_id).await;
            }
        }
    }

    /// Sends a room's due texts in order. False when a passing failure postponed the rest.
    async fn flush_texts(&self, room_id: &str) -> bool {
        while let Some(next) = self.due_outgoing(room_id).await {
            match self.post_outgoing(room_id, &next).await {
                Ok(_) => {}
                Err(error) if passing(&error) => {
                    self.postpone(room_id, &next.message.id).await;
                    return false;
                }
                Err(error) => self.refuse(room_id, &next.message.id, &error).await,
            }
        }
        true
    }

    /// When the next postponed message may go, if one waits.
    pub(crate) async fn next_retry_ms(&self) -> Option<u64> {
        let inner = self.inner.lock().await;
        let texts = inner
            .state
            .rooms
            .values()
            .filter_map(|room| room.outbox.iter().find(|outgoing| !outgoing.failed()).map(|outgoing| outgoing.retry_at_ms));
        let changes = inner.state.rooms.values().filter_map(Self::change_retry_ms);
        let uploads = inner
            .state
            .rooms
            .values()
            .flat_map(|room| room.media.transfers.values())
            .filter(|transfer| transfer.state == TransferState::Uploading);
        texts.chain(changes).chain(uploads.map(|transfer| transfer.retry_at_ms)).min()
    }

    /// Sends a failed or postponed message again, now.
    pub async fn retry_message(&self, room_id: &str, message_id: &str) -> Result<ChatMessage, SdkError> {
        let message = {
            let mut inner = self.inner.lock().await;
            let outgoing = find(inner.room_mut(room_id)?, message_id)?;
            outgoing.message.failure = None;
            outgoing.message.delivery = Some(Delivery::Pending);
            (outgoing.attempts, outgoing.retry_at_ms) = (0, 0);
            let message = outgoing.message.clone();
            self.persist(&inner);
            message
        };
        self.live.lock().expect("the live state lock").poke_outbox();
        Ok(message)
    }

    /// Takes a message out of the outbox without sending it.
    pub async fn discard_message(&self, room_id: &str, message_id: &str) -> Result<(), SdkError> {
        let mut inner = self.inner.lock().await;
        let room = inner.room_mut(room_id)?;
        room.outbox.retain(|outgoing| outgoing.message.id != message_id);
        room.media.transfers.retain(|_, transfer| transfer.message_id != message_id);
        self.persist(&inner);
        Ok(())
    }

    /// The room's first message that is neither failed nor waiting for its retry.
    async fn due_outgoing(&self, room_id: &str) -> Option<Outgoing> {
        let inner = self.inner.lock().await;
        let first = inner.state.rooms.get(room_id)?.outbox.iter().find(|outgoing| !outgoing.failed())?;
        (first.retry_at_ms <= now_ms()).then(|| first.clone())
    }

    /// Posts one outgoing text under its own id, and on success keeps it as sent.
    async fn post_outgoing(&self, room_id: &str, outgoing: &Outgoing) -> Result<ChatMessage, SdkError> {
        let accepted = self.send_envelope_as(room_id, &outgoing.text(), &outgoing.message.id).await?;
        self.taken(room_id, outgoing, accepted).await
    }

    /// The relay took a message: it leaves the outbox for the room's messages.
    async fn taken(&self, room_id: &str, outgoing: &Outgoing, accepted: Accepted) -> Result<ChatMessage, SdkError> {
        let mut inner = self.inner.lock().await;
        let room = inner.room_mut(room_id)?;
        room.outbox.retain(|queued| queued.message.id != outgoing.message.id);
        let stored = ChatMessage { seq: accepted.seq, delivery: None, failure: None, ..outgoing.message.clone() };
        room.within_burst(stored.author_kind);
        room.store_message(stored.clone());
        room.read_seq = room.read_seq.max(accepted.seq);
        let message = room.view(&stored, room.reached());
        self.persist(&inner);
        self.host.on_event(ClientEvent::Outgoing { message: message.clone() });
        Ok(message)
    }

    async fn postpone(&self, room_id: &str, message_id: &str) {
        let mut inner = self.inner.lock().await;
        let Some(outgoing) = inner.state.rooms.get_mut(room_id).and_then(|room| find(room, message_id).ok()) else { return };
        outgoing.attempts += 1;
        outgoing.retry_at_ms = now_ms() + retry_delay(outgoing.attempts);
        self.persist(&inner);
    }

    async fn refuse(&self, room_id: &str, message_id: &str, error: &SdkError) {
        let mut inner = self.inner.lock().await;
        let Some(outgoing) = inner.state.rooms.get_mut(room_id).and_then(|room| find(room, message_id).ok()) else { return };
        outgoing.message.failure = Some(error.to_string());
        outgoing.message.delivery = Some(Delivery::Failed);
        let message = outgoing.message.clone();
        self.persist(&inner);
        self.host.on_event(ClientEvent::Outgoing { message });
    }
}

/// An attachment of this person on its way out, from its first chunk.
fn uploading(message: &ChatMessage, attachment: &Attachment) -> Transfer {
    Transfer {
        message_id: message.id.clone(),
        sender: message.sender_device_id.clone(),
        total: attachment.chunks(),
        done: Default::default(),
        state: TransferState::Uploading,
        sha256: attachment.sha256.clone(),
        size: attachment.size,
        attempts: 0,
        retry_at_ms: 0,
    }
}

impl crate::room_state::RoomState {
    /// True when texts, chunks or changes of this person wait to go here.
    pub fn has_outgoing(&self) -> bool {
        !self.outbox.is_empty()
            || !self.changes.is_empty()
            || self.media.transfers.values().any(|transfer| transfer.state == TransferState::Uploading)
    }
}

/// The quote of a message the room holds, for a reply to it.
fn quoted(room: &crate::room_state::RoomState, id: &str) -> Result<Quote, SdkError> {
    let held = room.visible().find(|message| message.id == id && !message.deleted && !message.unreadable);
    let held = held.ok_or_else(|| SdkError::Invalid("the message to answer is not here".into()))?;
    let excerpt = buccanet_protocol::mutation::excerpt(&held.text);
    Ok(Quote { id: held.id.clone(), author_name: held.author_name.clone(), excerpt, available: true, deleted: false })
}

fn find<'a>(room: &'a mut crate::room_state::RoomState, message_id: &str) -> Result<&'a mut Outgoing, SdkError> {
    room.outbox
        .iter_mut()
        .find(|outgoing| outgoing.message.id == message_id)
        .ok_or_else(|| SdkError::Invalid(format!("no message {message_id} waits in the outbox")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_valid_message_ids_and_differ() {
        let (a, b) = (new_message_id(), new_message_id());
        assert!(buccanet_protocol::message::is_message_id(&a) && a != b);
    }

    #[test]
    fn retries_slow_down_to_a_ceiling() {
        assert!((1_000..=2_000).contains(&retry_delay(0)));
        assert!((8_000..=16_000).contains(&retry_delay(3)));
        assert!(retry_delay(30) <= RETRY_LONGEST_MS);
    }

    #[test]
    fn the_network_and_a_busy_relay_pass_while_a_refusal_waits_for_the_person() {
        assert!(passing(&SdkError::Network("down".into())));
        assert!(passing(&SdkError::Relay { status: 503, code: "x".into(), message: String::new() }));
        assert!(!passing(&SdkError::Relay { status: 403, code: "forbidden".into(), message: String::new() }));
        assert!(!passing(&SdkError::AgentBurst));
    }
}
