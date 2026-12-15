//! What the person does to a message, and the details behind it, as foreign languages call them:
//! reply, reply privately, edit, delete, react, pin, star, forward, the actions a message allows,
//! who reacted and how far each member got.

use buccanet_sdk as sdk;

use crate::messages::ChatMessage;
use crate::types::RoomInfo;
use crate::{BuccanetClient, BuccanetError};

/// What the person may do on a message now.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct MessageActions {
    pub reply: bool,
    pub copy: bool,
    pub react: bool,
    pub forward: bool,
    /// Forwarding waits until this device holds the attachments: say to open them first.
    pub forward_needs_download: bool,
    pub edit: bool,
    pub delete_for_everyone: bool,
    pub pin: bool,
    /// The message can be answered in a direct chat with its author (`reply_privately`).
    pub reply_privately: bool,
}

/// A private reply sent: the direct chat it went to, and the text as it waits in the outbox.
#[derive(Debug, Clone, uniffi::Record)]
pub struct PrivateReply {
    pub room: RoomInfo,
    pub message: ChatMessage,
}

/// One member's reaction to a message.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ReactionDetail {
    pub emoji: String,
    pub device_id: String,
    pub name: String,
    pub own: bool,
}

/// How far one other member got with a message of this person.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Receipt {
    pub device_id: String,
    pub name: String,
    pub received: bool,
    pub read: bool,
    /// When this device learned the member received the message, and read it, in milliseconds
    /// since the epoch; none when that came before the times it keeps.
    pub received_at_ms: Option<u64>,
    pub read_at_ms: Option<u64>,
}

impl From<sdk::MessageActions> for MessageActions {
    fn from(a: sdk::MessageActions) -> Self {
        Self {
            reply: a.reply,
            copy: a.copy,
            react: a.react,
            forward: a.forward,
            forward_needs_download: a.forward_needs_download,
            edit: a.edit,
            delete_for_everyone: a.delete_for_everyone,
            pin: a.pin,
            reply_privately: a.reply_privately,
        }
    }
}

fn messages(messages: Vec<sdk::ChatMessage>) -> Vec<ChatMessage> {
    messages.into_iter().map(Into::into).collect()
}

#[uniffi::export(async_runtime = "tokio")]
impl BuccanetClient {
    /// Sends a message of a type this version does not define, with its fallback text, and
    /// returns its seq: for tests of how the app shows what it cannot read.
    pub async fn send_unknown_type(&self, room_id: String, kind: String, fallback: String) -> Result<u64, BuccanetError> {
        Ok(self.client.send_unknown_type(&room_id, &kind, &fallback).await?)
    }

    /// Puts a text that answers `reply_to`, a message of the room, in the outbox.
    pub async fn queue_reply(&self, room_id: String, text: String, reply_to: String) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.queue_reply(&room_id, &text, &reply_to).await?.into())
    }

    /// Puts a text with a preview of its first link in the outbox, answering `reply_to` when set.
    pub async fn queue_with_preview(
        &self,
        room_id: String,
        text: String,
        reply_to: Option<String>,
        preview: crate::messages::LinkPreview,
    ) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.queue_with_preview(&room_id, &text, reply_to, preview.into()).await?.into())
    }

    /// Gives a message of this person a new text, within 15 minutes of writing it.
    pub async fn edit_message(&self, room_id: String, message_id: String, text: String) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.edit_message(&room_id, &message_id, &text).await?.into())
    }

    /// Deletes a message for every member: one of this person's within two days, or any as admin.
    pub async fn delete_for_everyone(&self, room_id: String, message_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.delete_for_everyone(&room_id, &message_id).await?)
    }

    /// Hides a message on this person's devices; `undo_delete_for_me` brings it back.
    pub async fn delete_for_me(&self, room_id: String, message_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.delete_for_me(&room_id, &message_id).await?)
    }

    pub async fn undo_delete_for_me(&self, room_id: String, message_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.undo_delete_for_me(&room_id, &message_id).await?)
    }

    /// Reacts with an emoji, replacing this person's reaction; an empty emoji takes it back.
    pub async fn react(&self, room_id: String, message_id: String, emoji: String) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.react(&room_id, &message_id, &emoji).await?.into())
    }

    /// Pins a message for every member for `duration_ms`, at most 30 days; 0 unpins it.
    pub async fn pin_message(&self, room_id: String, message_id: String, duration_ms: u64) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.pin_message(&room_id, &message_id, duration_ms).await?.into())
    }

    pub async fn set_starred(&self, room_id: String, message_id: String, starred: bool) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.set_starred(&room_id, &message_id, starred).await?.into())
    }

    /// Every starred message this device holds, newest first.
    pub async fn starred_messages(&self) -> Vec<ChatMessage> {
        messages(self.client.starred_messages().await)
    }

    /// Sends a copy of a message to other rooms, marked forwarded.
    pub async fn forward_message(
        &self,
        room_id: String,
        message_id: String,
        to_rooms: Vec<String>,
    ) -> Result<Vec<ChatMessage>, BuccanetError> {
        Ok(messages(self.client.forward_message(&room_id, &message_id, &to_rooms).await?))
    }

    /// Answers a message of a room in the direct chat with its author, opened or reused, quoting
    /// it with the room it was posted in.
    pub async fn reply_privately(&self, room_id: String, message_id: String, text: String) -> Result<PrivateReply, BuccanetError> {
        let reply = self.client.reply_privately(&room_id, &message_id, &text).await?;
        Ok(PrivateReply { room: reply.room.into(), message: reply.message.into() })
    }

    /// Opens the direct chat with a message's author with the message quoted in its draft; send
    /// the answer with `queue_reply(direct, text, message_id)`.
    pub async fn open_private_reply(&self, room_id: String, message_id: String) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.open_private_reply(&room_id, &message_id).await?.into())
    }

    /// What the person may do on a message now.
    pub async fn message_actions(&self, room_id: String, message_id: String) -> Result<MessageActions, BuccanetError> {
        Ok(self.client.message_actions(&room_id, &message_id).await?.into())
    }

    /// Who reacted to a message and with what, in the order they reacted.
    pub async fn reactions(&self, room_id: String, message_id: String) -> Result<Vec<ReactionDetail>, BuccanetError> {
        let details = self.client.reactions(&room_id, &message_id).await?;
        Ok(details.into_iter().map(|d| ReactionDetail { emoji: d.emoji, device_id: d.device_id, name: d.name, own: d.own }).collect())
    }

    /// How far each other member got with a message of this person.
    pub async fn receipts(&self, room_id: String, message_id: String) -> Result<Vec<Receipt>, BuccanetError> {
        let receipts = self.client.receipts(&room_id, &message_id).await?;
        let receipt = |r: sdk::Receipt| Receipt {
            device_id: r.device_id,
            name: r.name,
            received: r.received,
            read: r.read,
            received_at_ms: r.received_at_ms,
            read_at_ms: r.read_at_ms,
        };
        Ok(receipts.into_iter().map(receipt).collect())
    }
}
