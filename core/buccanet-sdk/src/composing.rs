//! Writing a message: a text, a reply, a forward, attachments, a poll or an event, checked
//! against the room's rules and saved in the outbox, which shows it at once and sends it.

use buccanet_protocol::envelope::Author;
use buccanet_protocol::gathering::{EventInfo, Poll};
use buccanet_protocol::media::Attachment;
use buccanet_protocol::message::LinkPreview;

use crate::client::Client;
use crate::error::SdkError;
use crate::events::{ChatMessage, Delivery, Quote};
use crate::gatherings::{EventView, PollView};
use crate::media::{AttachmentView, Transfer, TransferState};
use crate::mentions::mentioned;
use crate::messaging::check_sendable;
use crate::outbox::{Outgoing, new_message_id};
use crate::room_state::RoomState;
use crate::time::now_iso;

/// What a new text carries besides its words.
#[derive(Debug, Clone, Default)]
pub struct Compose {
    /// The id of the message it answers.
    pub reply_to: Option<String>,
    pub forwarded: bool,
    /// Attachments already in the media store.
    pub attachments: Vec<Attachment>,
    /// The text names every member; for room admins.
    pub mentions_all: bool,
    pub poll: Option<Poll>,
    pub event: Option<EventInfo>,
    /// A preview of the text's first link, made by this device.
    pub link_preview: Option<LinkPreview>,
    /// The quote of `reply_to` when its message sits in an older page of the store.
    pub stored_quote: Option<Quote>,
    /// A person shared as a contact card.
    pub contact: Option<crate::events::SharedContact>,
}

impl Client {
    /// Puts a text in the room's outbox and returns it at once as pending. The open stream sends
    /// it; `Outgoing` events tell the app when the relay took it or refused it.
    pub async fn queue_text(&self, room_id: &str, text: &str) -> Result<ChatMessage, SdkError> {
        self.queue_composed(room_id, text, Compose::default()).await
    }

    /// Puts a text that answers `reply_to`, a message of the room, in the outbox.
    pub async fn queue_reply(&self, room_id: &str, text: &str, reply_to: &str) -> Result<ChatMessage, SdkError> {
        let stored_quote = match self.stored_quote(room_id, reply_to).await? {
            Some(quote) => Some(quote),
            None => self.inner.lock().await.answered_elsewhere(room_id, reply_to),
        };
        let compose = Compose { reply_to: Some(reply_to.to_string()), stored_quote, ..Compose::default() };
        self.queue_composed(room_id, text, compose).await
    }

    /// The quote of a message that sits in an older page of the store, read from that page.
    pub(crate) async fn stored_quote(&self, room_id: &str, id: &str) -> Result<Option<Quote>, SdkError> {
        let pages = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            if room.messages.iter().any(|message| message.id == id) {
                return Ok(None);
            }
            room.cold.pages.iter().filter(|page| page.ids.iter().any(|held| held == id)).cloned().collect::<Vec<_>>()
        };
        for page in pages {
            let held =
                self.cold_messages(&page).await.into_iter().find(|message| message.id == id && !message.deleted && !message.unreadable);
            if let Some(held) = held {
                let excerpt = held.excerpt();
                return Ok(Some(Quote {
                    id: held.id,
                    author_name: held.author_name,
                    excerpt,
                    available: true,
                    deleted: false,
                    own: held.own,
                    origin: None,
                }));
            }
        }
        Ok(None)
    }

    /// Shares a person in a room as a contact card, which members may add. Only the card the
    /// person itself hands out goes: its name, kind, devices and the mailbox that takes invitations.
    pub async fn queue_contact(&self, room_id: &str, person_id: &str) -> Result<ChatMessage, SdkError> {
        let card = self.inner.lock().await.card_for(person_id)?;
        let text = format!("👤 {}", card.about.name);
        let compose = Compose { contact: Some(crate::events::SharedContact::of(card)), ..Compose::default() };
        self.queue_composed(room_id, &text, compose).await
    }

    /// Adds the person a message shared as a contact card, once its card checks out.
    pub async fn add_shared_contact(&self, room_id: &str, message_id: &str) -> Result<Vec<crate::contacts::Contact>, SdkError> {
        let card = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let held = room.messages.iter().find(|message| message.id == message_id).and_then(|message| message.contact.clone());
            held.ok_or_else(|| SdkError::Invalid("this message shares no contact".into()))?.card
        };
        self.add_card(card).await
    }

    /// Puts a text with a preview of its first link in the outbox, answering `reply_to` when set.
    /// The app makes the preview only when the person allows it, since fetching the page tells
    /// the site this device's address.
    pub async fn queue_with_preview(
        &self,
        room_id: &str,
        text: &str,
        reply_to: Option<String>,
        preview: LinkPreview,
    ) -> Result<ChatMessage, SdkError> {
        if !preview.valid() {
            return Err(SdkError::Invalid("this link preview cannot be sent".into()));
        }
        self.queue_composed(room_id, text, Compose { reply_to, link_preview: Some(preview), ..Compose::default() }).await
    }

    pub(crate) async fn queue_composed(&self, room_id: &str, text: &str, compose: Compose) -> Result<ChatMessage, SdkError> {
        let message = self.outgoing(room_id, text, compose).await?;
        self.live.lock().expect("the live state lock").poke_outbox();
        Ok(message)
    }

    /// Saves a new outgoing text and returns it.
    pub(crate) async fn outgoing(&self, room_id: &str, text: &str, compose: Compose) -> Result<ChatMessage, SdkError> {
        check_sendable(self.kind(), text, !compose.attachments.is_empty())?;
        let mut inner = self.inner.lock().await;
        let me = inner.me();
        let device_id = self.device_id();
        let room = inner.room_mut(room_id)?;
        if me.kind == buccanet_protocol::api::DeviceKind::Agent && !room.agent_may_send() {
            return Err(SdkError::AgentBurst);
        }
        if !room.may_write(&device_id) {
            return Err(SdkError::Invalid("only the room's admins write here".into()));
        }
        let message = compose.message(room, me, device_id, text)?;
        for attachment in &compose.attachments {
            room.media.transfers.insert(attachment.id.clone(), uploading(&message, attachment));
        }
        let (attachments, poll, event) = (compose.attachments, compose.poll, compose.event);
        room.outbox.push(Outgoing { message: message.clone(), attachments, poll, event, attempts: 0, retry_at_ms: 0 });
        (room.draft, room.draft_reply) = (None, None);
        self.persist(&inner);
        Ok(message)
    }
}

impl Compose {
    /// The text this device writes in a room, as it waits in the outbox.
    fn message(&self, room: &RoomState, me: Author, device_id: String, text: &str) -> Result<ChatMessage, SdkError> {
        let reply_to = match &self.stored_quote {
            Some(quote) => Some(quote.clone()),
            None => self.reply_to.as_deref().map(|id| draft_quote(room, id).map_or_else(|| quoted(room, id), Ok)).transpose()?,
        };
        Ok(ChatMessage {
            room_id: room.room_id.clone(),
            id: new_message_id(),
            mentions: mentioned(text, &room.members, &device_id),
            mentions_all: (self.mentions_all || names_everyone(text)) && room.is_admin(&device_id),
            sender_device_id: device_id,
            author_name: me.name,
            author_kind: me.kind,
            text: text.to_string(),
            at: now_iso(),
            own: true,
            delivery: Some(Delivery::Pending),
            reply_to,
            forwarded: self.forwarded,
            attachments: self.attachments.iter().map(|attachment| AttachmentView::of(attachment, TransferState::Uploading)).collect(),
            poll: self.poll.as_ref().map(PollView::of),
            event: self.event.as_ref().map(EventView::of),
            expires_at_ms: room.expiry_from(crate::time::now_ms()),
            link_preview: self.link_preview.clone().filter(LinkPreview::valid),
            contact: self.contact.clone(),
            ..ChatMessage::default()
        })
    }
}

/// True when a text names everyone with `@all` or `@everyone`, as a word of its own.
fn names_everyone(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?' | ':' | ';'))
        .any(|word| word.eq_ignore_ascii_case("@all") || word.eq_ignore_ascii_case("@everyone"))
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

/// The quote the draft keeps for `id`. A private reply's draft quotes a message of another room
/// (`open_private_reply`), so the text that answers it takes this quote.
fn draft_quote(room: &RoomState, id: &str) -> Option<Quote> {
    room.draft_reply.clone().filter(|quote| quote.id == id)
}

/// The quote of a message the room holds, for a reply to it.
pub(crate) fn quoted(room: &RoomState, id: &str) -> Result<Quote, SdkError> {
    let held = room.visible().find(|message| message.id == id && !message.deleted && !message.unreadable);
    let held = held.ok_or_else(|| SdkError::Invalid("the message to answer is not here".into()))?;
    let excerpt = held.excerpt();
    Ok(Quote {
        id: held.id.clone(),
        author_name: held.author_name.clone(),
        excerpt,
        available: true,
        deleted: false,
        own: held.own,
        origin: None,
    })
}
