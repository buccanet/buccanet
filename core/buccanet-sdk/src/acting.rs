//! What the person does to a message: edit, delete for everyone or for itself, react, pin, star,
//! forward, and what it may do on each message, so apps offer only the actions that work. The
//! details behind a message, who reacted and how far each member got, come from here too.

use buccanet_protocol::mutation::{Deletion, Edit, Pin, Reaction};
use serde::{Deserialize, Serialize};

use crate::changes::{Change, allowed};
use crate::client::Client;
use crate::composing::Compose;
use crate::error::SdkError;
use crate::events::{ChatMessage, ClientEvent};
use crate::media::AttachmentDraft;
use crate::mentions::mentioned;
use crate::prefs::Pref;
use crate::time::{now_iso, now_ms};

/// What the person may do on a message now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageActions {
    pub reply: bool,
    pub copy: bool,
    pub react: bool,
    pub forward: bool,
    /// Forwarding waits until this device holds the message's attachments: the app says to open
    /// them first.
    pub forward_needs_download: bool,
    pub edit: bool,
    pub delete_for_everyone: bool,
    pub pin: bool,
    /// The message can be answered in a direct chat with its author (`reply_privately`): another
    /// person, with a card, not blocked, reachable.
    pub reply_privately: bool,
}

/// One member's reaction to a message, for the details sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReactionDetail {
    pub emoji: String,
    pub device_id: String,
    pub name: String,
    pub own: bool,
}

/// How far one other member got with a message of this person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub device_id: String,
    pub name: String,
    pub received: bool,
    pub read: bool,
    /// When this device learned the member received the message, and read it, in milliseconds
    /// since the epoch; none when that came before the times this device keeps.
    pub received_at_ms: Option<u64>,
    pub read_at_ms: Option<u64>,
}

impl Client {
    /// Gives a message of this person a new text, within 15 minutes of writing it. A text still in
    /// the outbox changes in place.
    pub async fn edit_message(&self, room_id: &str, message_id: &str, text: &str) -> Result<ChatMessage, SdkError> {
        if text.trim().is_empty() {
            return Err(SdkError::Invalid("an edit needs text".into()));
        }
        if let Some(message) = self.edit_waiting(room_id, message_id, text).await? {
            return Ok(message);
        }
        let mentions = {
            let inner = self.inner.lock().await;
            mentioned(text, &inner.room(room_id)?.members, &self.device_id())
        };
        let edit = Edit { target: message_id.to_string(), text: text.to_string(), at: now_iso(), mentions, question: None };
        self.queue_change(room_id, Change::Edit(edit)).await
    }

    /// Edits a text that waits in the outbox, if it is one.
    async fn edit_waiting(&self, room_id: &str, message_id: &str, text: &str) -> Result<Option<ChatMessage>, SdkError> {
        let mut inner = self.inner.lock().await;
        let members = inner.room(room_id)?.members.clone();
        let me = self.device_id();
        let room = inner.room_mut(room_id)?;
        let Some(waiting) = room.outbox.iter_mut().find(|outgoing| outgoing.message.id == message_id) else { return Ok(None) };
        (waiting.message.text, waiting.message.mentions) = (text.to_string(), mentioned(text, &members, &me));
        let message = waiting.message.clone();
        self.persist(&inner);
        self.host.on_event(ClientEvent::Outgoing { message: message.clone() });
        Ok(Some(message))
    }

    /// Deletes a message for every member: one of this person's within two days, or any as an
    /// admin. A text still in the outbox is simply not sent.
    pub async fn delete_for_everyone(&self, room_id: &str, message_id: &str) -> Result<(), SdkError> {
        let waiting = self.inner.lock().await.room(room_id)?.outbox.iter().any(|outgoing| outgoing.message.id == message_id);
        if waiting {
            return self.discard_message(room_id, message_id).await;
        }
        self.queue_change(room_id, Change::Deletion(Deletion { target: message_id.to_string(), at: now_iso() })).await.map(|_| ())
    }

    /// Hides a message on this person's devices only; `undo_delete_for_me` brings it back.
    pub async fn delete_for_me(&self, room_id: &str, message_id: &str) -> Result<(), SdkError> {
        self.set_hidden(room_id, message_id, true).await
    }

    pub async fn undo_delete_for_me(&self, room_id: &str, message_id: &str) -> Result<(), SdkError> {
        self.set_hidden(room_id, message_id, false).await
    }

    async fn set_hidden(&self, room_id: &str, message_id: &str, hidden: bool) -> Result<(), SdkError> {
        self.inner.lock().await.room(room_id)?;
        let pref = Pref::Hidden { room_id: room_id.into(), message_id: message_id.into() };
        self.set_pref(pref, serde_json::json!(hidden)).await
    }

    /// Reacts to a message with an emoji, replacing this person's reaction; an empty emoji takes
    /// it back.
    pub async fn react(&self, room_id: &str, message_id: &str, emoji: &str) -> Result<ChatMessage, SdkError> {
        if !buccanet_protocol::mutation::is_reaction(emoji) {
            return Err(SdkError::Invalid("a reaction is one emoji".into()));
        }
        self.queue_change(room_id, Change::Reaction(Reaction { target: message_id.to_string(), emoji: emoji.to_string() })).await
    }

    /// Pins a message for every member for `duration_ms`, at most 30 days; 0 unpins it.
    pub async fn pin_message(&self, room_id: &str, message_id: &str, duration_ms: u64) -> Result<ChatMessage, SdkError> {
        let until_ms = if duration_ms == 0 { 0 } else { now_ms() + duration_ms };
        self.queue_change(room_id, Change::Pin(Pin { target: message_id.to_string(), until_ms })).await
    }

    /// Stars a message for this person, on each of its devices, or takes the star off.
    pub async fn set_starred(&self, room_id: &str, message_id: &str, starred: bool) -> Result<ChatMessage, SdkError> {
        let held = self.inner.lock().await.room(room_id)?.messages.iter().any(|message| message.id == message_id);
        if !held {
            return Err(SdkError::Invalid("no such message".into()));
        }
        let pref = Pref::Star { room_id: room_id.into(), message_id: message_id.into() };
        self.set_pref(pref, serde_json::json!(starred)).await?;
        let inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let message = room.messages.iter().find(|message| message.id == message_id).map(|message| room.view(message, room.reached()));
        message.ok_or_else(|| SdkError::Invalid("no such message".into()))
    }

    /// Every starred message this device holds, newest first.
    pub async fn starred_messages(&self) -> Vec<ChatMessage> {
        let (mut starred, older) = {
            let inner = self.inner.lock().await;
            let rooms = inner.state.rooms.values();
            let hot: Vec<ChatMessage> = rooms
                .clone()
                .flat_map(|room| {
                    room.visible()
                        .filter(|message| room.marks.starred.contains(&message.id))
                        .map(|message| room.view(message, room.reached()))
                })
                .collect();
            let older: Vec<_> = rooms
                .filter(|room| !room.marks.starred.is_empty() && !room.cold.pages.is_empty())
                .map(|room| (room.room_id.clone(), room.cold.pages.clone(), room.marks.starred.clone()))
                .collect();
            (hot, older)
        };
        for (room_id, pages, stars) in older {
            let messages = self.all_cold_messages(&pages).await.into_iter().filter(|message| stars.contains(&message.id)).collect();
            starred.extend(self.shown(&room_id, messages).await.unwrap_or_default());
        }
        starred.sort_by(|a, b| b.at.cmp(&a.at));
        starred
    }

    /// Sends a copy of a message to other rooms, marked forwarded.
    pub async fn forward_message(&self, room_id: &str, message_id: &str, to_rooms: &[String]) -> Result<Vec<ChatMessage>, SdkError> {
        let message = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let held = room.visible().find(|message| message.id == message_id && !message.deleted && !message.unreadable);
            held.cloned().ok_or_else(|| SdkError::Invalid("there is nothing to forward".into()))?
        };
        let drafts = self.forwarded_drafts(&message).await?;
        let mut sent = Vec::new();
        for to in to_rooms {
            let compose = Compose { forwarded: true, ..Compose::default() };
            let queued = match drafts.is_empty() {
                true => self.queue_composed(to, &message.text, compose).await?,
                false => self.queue_drafts(to, &message.text, drafts.clone(), compose).await?,
            };
            sent.push(queued);
        }
        Ok(sent)
    }

    /// The attachments of a message to forward, with the bytes this device holds of each.
    async fn forwarded_drafts(&self, message: &ChatMessage) -> Result<Vec<AttachmentDraft>, SdkError> {
        let mut drafts = Vec::new();
        for attachment in &message.attachments {
            let bytes = self.media(&attachment.id).await;
            let bytes =
                bytes.ok_or_else(|| SdkError::Invalid("an attachment is not on this device yet; open it before forwarding".into()))?;
            drafts.push(AttachmentDraft {
                kind: Some(attachment.kind),
                mime: attachment.mime.clone(),
                name: attachment.name.clone(),
                bytes,
                width: attachment.width,
                height: attachment.height,
                duration_ms: attachment.duration_ms,
                waveform: attachment.waveform.clone(),
                thumbnail: self.media_thumbnail(&attachment.id).await.unwrap_or_default(),
            });
        }
        Ok(drafts)
    }
}

impl Client {
    /// What the person may do on a message now.
    pub async fn message_actions(&self, room_id: &str, message_id: &str) -> Result<MessageActions, SdkError> {
        let (actions, attachments) = self.actions_now(room_id, message_id).await?;
        let mut held = true;
        for attachment in &attachments {
            held &= self.media(attachment).await.is_some();
        }
        Ok(MessageActions { forward: actions.forward && held, forward_needs_download: actions.forward && !held, ..actions })
    }

    /// The actions the room's state allows, and the ids of the message's attachments.
    async fn actions_now(&self, room_id: &str, message_id: &str) -> Result<(MessageActions, Vec<String>), SdkError> {
        let inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        if room.outbox.iter().any(|outgoing| outgoing.message.id == message_id) {
            return Ok((MessageActions { copy: true, edit: true, delete_for_everyone: true, ..MessageActions::default() }, Vec::new()));
        }
        let Some(target) = room.messages.iter().find(|message| message.id == message_id) else {
            return Ok((MessageActions::default(), Vec::new()));
        };
        let attachments = target.attachments.iter().map(|attachment| attachment.id.clone()).collect();
        let content = !target.deleted && !target.unreadable;
        let sender = inner.sender(&self.device_id());
        let author_key = inner.sender(&target.sender_device_id).key;
        let may = |change: Change| content && allowed(room, target, &sender, &author_key, &change);
        let target_id = target.id.clone();
        let now = now_iso();
        // A member who cannot write in the room, as in an announcement room, answers privately.
        let writes = room.may_write(&self.device_id());
        let actions = MessageActions {
            reply: content && writes,
            copy: content,
            react: may(Change::Reaction(Reaction { target: target_id.clone(), emoji: String::new() })),
            forward: content,
            forward_needs_download: false,
            edit: may(Change::Edit(Edit {
                target: target_id.clone(),
                text: "x".into(),
                at: now.clone(),
                mentions: Vec::new(),
                question: None,
            })),
            delete_for_everyone: may(Change::Deletion(Deletion { target: target_id.clone(), at: now })),
            pin: may(Change::Pin(Pin { target: target_id, until_ms: 1 })),
            reply_privately: inner.private_reply_target(room_id, message_id).is_ok(),
        };
        Ok((actions, attachments))
    }

    /// Who reacted to a message and with what, in the order they reacted.
    pub async fn reactions(&self, room_id: &str, message_id: &str) -> Result<Vec<ReactionDetail>, SdkError> {
        let inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let mut marks: Vec<_> = room.marks.reactions.get(message_id).map(|by| by.values().cloned().collect()).unwrap_or_default();
        marks.sort_by_key(|mark: &crate::marks::ReactionMark| mark.seq);
        let name = |device_id: &str| room.member(device_id).map_or_else(|| "Former member".to_string(), |member| member.name.clone());
        Ok(marks
            .into_iter()
            .map(|mark| ReactionDetail { name: name(&mark.device_id), emoji: mark.emoji, device_id: mark.device_id, own: mark.own })
            .collect())
    }

    /// How far each other member got with a message of this person.
    pub async fn receipts(&self, room_id: &str, message_id: &str) -> Result<Vec<Receipt>, SdkError> {
        let inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let Some(message) = room.messages.iter().find(|message| message.id == message_id && message.own) else { return Ok(Vec::new()) };
        Ok(room
            .members
            .iter()
            .filter(|member| !member.own)
            .map(|member| {
                let position = room.positions.get(&member.device_id).copied().unwrap_or_default();
                let (received, read) = (position.received >= message.seq, position.read >= message.seq);
                let (received_at_ms, read_at_ms) = room.reached_at(&member.device_id, message.seq);
                Receipt { device_id: member.device_id.clone(), name: member.name.clone(), received, read, received_at_ms, read_at_ms }
            })
            .collect())
    }
}
