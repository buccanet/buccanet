//! Sending photos, videos, voice messages and files. The app prepares each one with the
//! platform's own tools (compressed, a thumbnail, the size of the picture, the length and
//! waveform of a recording) and hands the bytes over; the core keeps them in the media store,
//! sends the message with their descriptions through the outbox, then the bytes in chunks after
//! it, in order, resuming where it stopped after a failure or a restart.

use buccanet_protocol::crypto::sha256;
use buccanet_protocol::media::{
    ATTACHMENT_MAX_BYTES, ATTACHMENTS_MAX, Attachment, AttachmentKind, CHUNK_BYTES, Chunk, THUMBNAIL_MAX_BYTES, chunk_count,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::client::Client;
use crate::composing::Compose;
use crate::error::SdkError;
use crate::events::{ChatMessage, ClientEvent};
use crate::media_store::{MediaStore, media_key, part_key};
use crate::outbox::{new_message_id, passing, retry_delay};
use crate::time::now_ms;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TransferState {
    Uploading,
    Downloading,
    Ready,
    Failed,
}

/// An attachment as apps show it: its description, and how far its bytes got.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentView {
    pub id: String,
    pub kind: AttachmentKind,
    pub mime: String,
    #[serde(default)]
    pub name: Option<String>,
    pub size: u64,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub waveform: Vec<u8>,
    pub state: TransferState,
    pub done: u32,
    pub total: u32,
}

impl AttachmentView {
    pub fn of(attachment: &Attachment, state: TransferState) -> Self {
        Self {
            id: attachment.id.clone(),
            kind: attachment.kind,
            mime: attachment.mime.clone(),
            name: attachment.name.clone(),
            size: attachment.size,
            width: attachment.width,
            height: attachment.height,
            duration_ms: attachment.duration_ms,
            waveform: attachment.waveform.clone(),
            state,
            done: 0,
            total: attachment.chunks(),
        }
    }
}

/// What the app hands over for one attachment, prepared with the platform's tools.
#[derive(Debug, Clone, Default)]
pub struct AttachmentDraft {
    pub kind: Option<AttachmentKind>,
    pub mime: String,
    pub name: Option<String>,
    pub bytes: Vec<u8>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub waveform: Vec<u8>,
    pub thumbnail: Vec<u8>,
}

/// How an attachment's bytes move: chunks received or sent so far, and its state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub message_id: String,
    /// The member whose chunks count: the attachment's sender.
    pub sender: String,
    pub total: u32,
    #[serde(default)]
    pub done: BTreeSet<u32>,
    pub state: TransferState,
    #[serde(default)]
    pub sha256: Vec<u8>,
    #[serde(default)]
    pub size: u64,
    /// Passing failures of an upload, and when the next attempt may start.
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub retry_at_ms: u64,
}

/// The transfers of a room's attachments, by attachment id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaState {
    #[serde(default)]
    pub transfers: BTreeMap<String, Transfer>,
}

impl MediaState {
    /// The next chunk to send: the first upload whose message the relay took, and its next index.
    pub fn next_upload(&self, waiting: &BTreeSet<String>, now: u64) -> Option<(String, u32)> {
        let (id, transfer) = self
            .transfers
            .iter()
            .find(|(_, transfer)| transfer.state == TransferState::Uploading && !waiting.contains(&transfer.message_id))?;
        let next = (0..transfer.total).find(|index| !transfer.done.contains(index))?;
        (transfer.retry_at_ms <= now).then(|| (id.clone(), next))
    }

    pub fn view(&self, attachment: &AttachmentView) -> AttachmentView {
        match self.transfers.get(&attachment.id) {
            Some(transfer) => AttachmentView { state: transfer.state, done: transfer.done.len() as u32, ..attachment.clone() },
            None => attachment.clone(),
        }
    }
}

/// Checks a draft and describes it.
fn describe(draft: &AttachmentDraft, id: String) -> Result<Attachment, SdkError> {
    let size = draft.bytes.len() as u64;
    if !(1..=ATTACHMENT_MAX_BYTES).contains(&size) {
        return Err(SdkError::AttachmentTooLarge { max_bytes: ATTACHMENT_MAX_BYTES });
    }
    if draft.thumbnail.len() > THUMBNAIL_MAX_BYTES {
        return Err(SdkError::Invalid("a thumbnail holds 8 KB at most".into()));
    }
    let attachment = Attachment {
        id,
        kind: draft.kind.unwrap_or(AttachmentKind::File),
        mime: draft.mime.clone(),
        name: draft.name.clone(),
        size,
        sha256: sha256(&draft.bytes),
        width: draft.width,
        height: draft.height,
        duration_ms: draft.duration_ms,
        waveform: draft.waveform.clone(),
        thumbnail: draft.thumbnail.clone(),
    };
    if !attachment.valid() {
        return Err(SdkError::Invalid("this attachment cannot be sent".into()));
    }
    Ok(attachment)
}

impl Client {
    /// Uses a store for the bytes of attachments; set it once at startup, before following.
    pub fn set_media_store(&self, store: std::sync::Arc<dyn MediaStore>) {
        *self.media.write().expect("the media store lock") = Some(store);
    }

    pub(crate) fn media_store(&self) -> Result<std::sync::Arc<dyn MediaStore>, SdkError> {
        self.media.read().expect("the media store lock").clone().ok_or_else(|| SdkError::State("no media store is set".into()))
    }

    /// Keeps the attachments in the media store and puts the message that carries them in the
    /// outbox; their chunks follow once the relay took it.
    pub async fn queue_media(
        &self,
        room_id: &str,
        caption: &str,
        drafts: Vec<AttachmentDraft>,
        reply_to: Option<String>,
    ) -> Result<ChatMessage, SdkError> {
        self.queue_drafts(room_id, caption, drafts, Compose { reply_to, ..Compose::default() }).await
    }

    /// Keeps the drafts' bytes in the media store and queues the message that describes them.
    pub(crate) async fn queue_drafts(
        &self,
        room_id: &str,
        caption: &str,
        drafts: Vec<AttachmentDraft>,
        compose: Compose,
    ) -> Result<ChatMessage, SdkError> {
        if drafts.is_empty() || drafts.len() > ATTACHMENTS_MAX {
            return Err(SdkError::Invalid(format!("a message carries 1 to {ATTACHMENTS_MAX} attachments")));
        }
        let store = self.media_store()?;
        let mut attachments = Vec::new();
        for draft in &drafts {
            let attachment = describe(draft, new_message_id())?;
            keep(store.as_ref(), &attachment.id, &draft.bytes).await?;
            if !attachment.thumbnail.is_empty() {
                store.put(&format!("thumb/{}", attachment.id), attachment.thumbnail.clone()).await.map_err(SdkError::State)?;
            }
            attachments.push(attachment);
        }
        self.queue_composed(room_id, caption, Compose { attachments, ..compose }).await
    }

    /// The bytes of an attachment this device holds, whole.
    pub async fn media(&self, attachment_id: &str) -> Option<Vec<u8>> {
        self.media_store().ok()?.get(&media_key(attachment_id)).await
    }

    /// The thumbnail of an attachment, from the message that described it.
    pub async fn media_thumbnail(&self, attachment_id: &str) -> Option<Vec<u8>> {
        self.media_store().ok()?.get(&format!("thumb/{attachment_id}")).await
    }

    /// Stops sending an attachment; the chunks not sent yet stay on the device, so
    /// `resume_upload` carries on where it stopped.
    pub async fn cancel_upload(&self, room_id: &str, attachment_id: &str) -> Result<(), SdkError> {
        self.set_upload(room_id, attachment_id, TransferState::Uploading, TransferState::Failed).await
    }

    /// Sends a stopped or failed attachment again, from its first chunk not sent.
    pub async fn resume_upload(&self, room_id: &str, attachment_id: &str) -> Result<(), SdkError> {
        self.set_upload(room_id, attachment_id, TransferState::Failed, TransferState::Uploading).await?;
        self.live.lock().expect("the live state lock").poke_outbox();
        Ok(())
    }

    async fn set_upload(&self, room_id: &str, attachment_id: &str, from: TransferState, to: TransferState) -> Result<(), SdkError> {
        {
            let mut inner = self.inner.lock().await;
            let me = self.device_id();
            let transfer = inner.room_mut(room_id)?.media.transfers.get_mut(attachment_id);
            let transfer = transfer.filter(|transfer| transfer.sender == me && transfer.state == from);
            let transfer = transfer.ok_or_else(|| SdkError::Invalid("no such upload of this device".into()))?;
            (transfer.state, transfer.attempts, transfer.retry_at_ms) = (to, 0, 0);
            self.persist(&inner);
        }
        self.announce_any(room_id, attachment_id).await;
        Ok(())
    }

    /// Shows again the message that carries an attachment, whatever its state: a sent one as
    /// updated, one still in the outbox as outgoing.
    async fn announce_any(&self, room_id: &str, attachment: &str) {
        let event = {
            let inner = self.inner.lock().await;
            let Some(room) = inner.state.rooms.get(room_id) else { return };
            let Some(transfer) = room.media.transfers.get(attachment) else { return };
            let id = &transfer.message_id;
            let sent = room.messages.iter().find(|message| &message.id == id);
            let sent = sent.map(|message| ClientEvent::MessageUpdated { message: room.view(message, room.reached()) });
            let waiting = || {
                let outgoing = room.outbox.iter().find(|outgoing| &outgoing.message.id == id)?;
                Some(ClientEvent::Outgoing { message: room.view(&outgoing.message, room.reached()) })
            };
            sent.or_else(waiting)
        };
        if let Some(event) = event {
            self.host.on_event(event);
        }
    }

    /// Sends a room's due chunks in order. False when a passing failure postponed the rest.
    pub(crate) async fn flush_uploads(&self, room_id: &str) -> bool {
        loop {
            let next = {
                let inner = self.inner.lock().await;
                let Some(room) = inner.state.rooms.get(room_id) else { return true };
                let waiting: BTreeSet<String> = room.outbox.iter().map(|outgoing| outgoing.message.id.clone()).collect();
                room.media.next_upload(&waiting, now_ms())
            };
            let Some((attachment, index)) = next else { return true };
            if !self.upload_chunk(room_id, &attachment, index).await {
                return false;
            }
        }
    }

    /// Sends one chunk. False when a passing failure postponed it.
    async fn upload_chunk(&self, room_id: &str, attachment: &str, index: u32) -> bool {
        let Ok(store) = self.media_store() else { return false };
        let Some(bytes) = store.get(&part_key(attachment, index)).await else {
            self.end_upload(room_id, attachment, TransferState::Failed).await;
            return true;
        };
        let chunk = buccanet_protocol::envelope::Envelope::Chunk(Chunk { attachment: attachment.to_string(), index, bytes });
        match self.send_envelope_as(room_id, &chunk, &format!("{attachment}.{index}")).await {
            Ok(_) => {
                store.delete(&part_key(attachment, index)).await;
                self.chunk_sent(room_id, attachment, index).await;
                true
            }
            Err(error) if passing(&error) => {
                self.postpone_upload(room_id, attachment).await;
                false
            }
            Err(_) => {
                self.end_upload(room_id, attachment, TransferState::Failed).await;
                true
            }
        }
    }

    async fn chunk_sent(&self, room_id: &str, attachment: &str, index: u32) {
        let event = {
            let mut inner = self.inner.lock().await;
            let Some(transfer) = inner.state.rooms.get_mut(room_id).and_then(|room| room.media.transfers.get_mut(attachment)) else {
                return;
            };
            transfer.done.insert(index);
            (transfer.attempts, transfer.retry_at_ms) = (0, 0);
            let (done, total, message_id) = (transfer.done.len() as u32, transfer.total, transfer.message_id.clone());
            if done == total {
                transfer.state = TransferState::Ready;
            }
            self.persist(&inner);
            ClientEvent::Transfer { room_id: room_id.into(), message_id, attachment_id: attachment.into(), done, total }
        };
        self.host.on_event(event);
        self.announce_message_of(room_id, attachment).await;
    }

    async fn postpone_upload(&self, room_id: &str, attachment: &str) {
        let mut inner = self.inner.lock().await;
        let Some(transfer) = inner.state.rooms.get_mut(room_id).and_then(|room| room.media.transfers.get_mut(attachment)) else { return };
        transfer.attempts += 1;
        transfer.retry_at_ms = now_ms() + retry_delay(transfer.attempts);
        self.persist(&inner);
    }

    pub(crate) async fn end_upload(&self, room_id: &str, attachment: &str, state: TransferState) {
        {
            let mut inner = self.inner.lock().await;
            let Some(transfer) = inner.state.rooms.get_mut(room_id).and_then(|room| room.media.transfers.get_mut(attachment)) else {
                return;
            };
            transfer.state = state;
            self.persist(&inner);
        }
        self.announce_message_of(room_id, attachment).await;
    }

    /// Shows again the message that carries an attachment, once its state changed.
    pub(crate) async fn announce_message_of(&self, room_id: &str, attachment: &str) {
        let message = {
            let inner = self.inner.lock().await;
            let Some(room) = inner.state.rooms.get(room_id) else { return };
            let Some(transfer) = room.media.transfers.get(attachment) else { return };
            if transfer.state != TransferState::Ready && transfer.state != TransferState::Failed {
                return;
            }
            let held = room.messages.iter().find(|message| message.id == transfer.message_id);
            held.map(|message| room.view(message, room.reached()))
        };
        if let Some(message) = message {
            self.host.on_event(ClientEvent::MessageUpdated { message });
        }
    }
}

/// Keeps an attachment's bytes whole for this device, and in chunks for sending.
async fn keep(store: &dyn MediaStore, id: &str, bytes: &[u8]) -> Result<(), SdkError> {
    store.put(&media_key(id), bytes.to_vec()).await.map_err(SdkError::State)?;
    for (index, part) in bytes.chunks(CHUNK_BYTES).enumerate() {
        store.put(&part_key(id, index as u32), part.to_vec()).await.map_err(SdkError::State)?;
    }
    debug_assert_eq!(bytes.chunks(CHUNK_BYTES).count() as u32, chunk_count(bytes.len() as u64));
    Ok(())
}
