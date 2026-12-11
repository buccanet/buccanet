//! Receiving photos, videos, voice messages and files: a text describes each attachment, its
//! chunks follow from the same sender and land in the media store, and once all arrived the
//! device joins them and checks them against the hash the description carries. Only the
//! attachment's sender counts, so no other member can slip bytes in.

use std::fmt;

use buccanet_protocol::crypto::sha256;
use buccanet_protocol::media::{Attachment, Chunk};

use crate::client::{Client, Inner};
use crate::events::ClientEvent;
use crate::media::{Transfer, TransferState};
use crate::media_store::{media_key, part_key};
use crate::processing::{Action, Outcome};

/// A chunk that checked out, on its way to the store. Its bytes stay out of logs.
#[derive(Clone, PartialEq)]
pub struct ReceivedChunk {
    pub room_id: String,
    pub chunk: Chunk,
}

impl fmt::Debug for ReceivedChunk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "chunk {} of attachment {} in room {}", self.chunk.index, self.chunk.attachment, self.room_id)
    }
}

impl Inner {
    /// Starts the transfer of each attachment a received text describes, and keeps its thumbnail.
    pub(crate) fn expect_attachments(&mut self, room_id: &str, message_id: &str, sender: &str, attachments: &[Attachment]) -> Vec<Action> {
        let Some(room) = self.state.rooms.get_mut(room_id) else { return Vec::new() };
        let mut actions = Vec::new();
        for attachment in attachments {
            let transfer = Transfer {
                message_id: message_id.to_string(),
                sender: sender.to_string(),
                total: attachment.chunks(),
                done: Default::default(),
                state: TransferState::Downloading,
                sha256: attachment.sha256.clone(),
                size: attachment.size,
                attempts: 0,
                retry_at_ms: 0,
            };
            room.media.transfers.entry(attachment.id.clone()).or_insert(transfer);
            if !attachment.thumbnail.is_empty() {
                actions.push(Action::KeepThumbnail { id: attachment.id.clone(), bytes: attachment.thumbnail.clone() });
            }
        }
        actions
    }

    /// Takes a chunk from the attachment's sender, once, for an attachment still on its way.
    pub(crate) fn on_chunk(&mut self, room_id: &str, sender: &str, chunk: Chunk) -> Outcome {
        let Some(transfer) = self.state.rooms.get(room_id).and_then(|room| room.media.transfers.get(&chunk.attachment)) else {
            return Outcome::default();
        };
        let fresh = transfer.sender == sender && transfer.state == TransferState::Downloading && chunk.index < transfer.total;
        if !fresh || transfer.done.contains(&chunk.index) {
            return Outcome::default();
        }
        Outcome { events: Vec::new(), actions: vec![Action::StoreChunk(ReceivedChunk { room_id: room_id.to_string(), chunk })] }
    }
}

impl Client {
    /// Keeps a received chunk, and joins the attachment once its last chunk arrived.
    pub(crate) async fn store_chunk(&self, received: &ReceivedChunk) -> Result<(), crate::error::SdkError> {
        let store = self.media_store()?;
        let (room_id, attachment, index) = (&received.room_id, &received.chunk.attachment, received.chunk.index);
        store.put(&part_key(attachment, index), received.chunk.bytes.clone()).await.map_err(crate::error::SdkError::State)?;
        let progress = {
            let mut inner = self.inner.lock().await;
            let Some(transfer) = inner.state.rooms.get_mut(room_id).and_then(|room| room.media.transfers.get_mut(attachment)) else {
                return Ok(());
            };
            transfer.done.insert(index);
            let progress = (transfer.message_id.clone(), transfer.done.len() as u32, transfer.total, transfer.clone());
            self.persist(&inner);
            progress
        };
        let (message_id, done, total, transfer) = progress;
        self.host.on_event(ClientEvent::Transfer { room_id: room_id.clone(), message_id, attachment_id: attachment.clone(), done, total });
        if done == total {
            let state = self.join_parts(attachment, &transfer).await;
            self.end_upload(room_id, attachment, state).await;
        }
        Ok(())
    }

    /// Joins an attachment's chunks and checks them against its size and hash.
    async fn join_parts(&self, attachment: &str, transfer: &Transfer) -> TransferState {
        let Ok(store) = self.media_store() else { return TransferState::Failed };
        let mut bytes = Vec::with_capacity(transfer.size as usize);
        for index in 0..transfer.total {
            match store.get(&part_key(attachment, index)).await {
                Some(part) => bytes.extend(part),
                None => return TransferState::Failed,
            }
        }
        let whole = bytes.len() as u64 == transfer.size && sha256(&bytes) == transfer.sha256;
        let kept = whole && store.put(&media_key(attachment), bytes).await.is_ok();
        for index in 0..transfer.total {
            store.delete(&part_key(attachment, index)).await;
        }
        if kept { TransferState::Ready } else { TransferState::Failed }
    }

    /// Drops the bytes of attachments deleted for everyone.
    pub(crate) async fn forget_media(&self, ids: &[String]) -> Result<(), crate::error::SdkError> {
        let store = self.media_store()?;
        for id in ids {
            store.delete(&media_key(id)).await;
            store.delete(&format!("thumb/{id}")).await;
        }
        Ok(())
    }

    pub(crate) async fn keep_thumbnail(&self, id: &str, bytes: &[u8]) -> Result<(), crate::error::SdkError> {
        self.media_store()?.put(&format!("thumb/{id}"), bytes.to_vec()).await.map_err(crate::error::SdkError::State)
    }
}
