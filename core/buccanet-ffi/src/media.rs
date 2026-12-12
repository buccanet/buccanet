//! Photos, videos, voice messages and files as foreign languages see them: what the app hands
//! over, how an attachment shows, and the calls that send and read them. Native apps name a
//! folder for the bytes with `set_media_dir`.

use std::sync::Arc;

use buccanet_sdk as sdk;

use crate::messages::ChatMessage;
use crate::{BuccanetClient, BuccanetError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AttachmentKind {
    Image,
    Video,
    Voice,
    Audio,
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TransferState {
    Uploading,
    Downloading,
    Ready,
    Failed,
}

/// An attachment as apps show it, and how far its bytes got: `done` of `total` chunks.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AttachmentView {
    pub id: String,
    pub kind: AttachmentKind,
    pub mime: String,
    pub name: Option<String>,
    pub size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub waveform: Vec<u8>,
    pub state: TransferState,
    pub done: u32,
    pub total: u32,
}

/// What the app hands over for one attachment, prepared with the platform's tools: compressed,
/// with a thumbnail of 8 KB at most, the size of a picture, the length and waveform of a recording.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AttachmentDraft {
    pub kind: AttachmentKind,
    pub mime: String,
    pub name: Option<String>,
    pub bytes: Vec<u8>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub waveform: Vec<u8>,
    pub thumbnail: Vec<u8>,
}

impl From<sdk::AttachmentKind> for AttachmentKind {
    fn from(kind: sdk::AttachmentKind) -> Self {
        match kind {
            sdk::AttachmentKind::Image => AttachmentKind::Image,
            sdk::AttachmentKind::Video => AttachmentKind::Video,
            sdk::AttachmentKind::Voice => AttachmentKind::Voice,
            sdk::AttachmentKind::Audio => AttachmentKind::Audio,
            sdk::AttachmentKind::File => AttachmentKind::File,
        }
    }
}

impl From<AttachmentKind> for sdk::AttachmentKind {
    fn from(kind: AttachmentKind) -> Self {
        match kind {
            AttachmentKind::Image => sdk::AttachmentKind::Image,
            AttachmentKind::Video => sdk::AttachmentKind::Video,
            AttachmentKind::Voice => sdk::AttachmentKind::Voice,
            AttachmentKind::Audio => sdk::AttachmentKind::Audio,
            AttachmentKind::File => sdk::AttachmentKind::File,
        }
    }
}

impl From<sdk::TransferState> for TransferState {
    fn from(state: sdk::TransferState) -> Self {
        match state {
            sdk::TransferState::Uploading => TransferState::Uploading,
            sdk::TransferState::Downloading => TransferState::Downloading,
            sdk::TransferState::Ready => TransferState::Ready,
            sdk::TransferState::Failed => TransferState::Failed,
        }
    }
}

impl From<TransferState> for sdk::TransferState {
    fn from(state: TransferState) -> Self {
        match state {
            TransferState::Uploading => sdk::TransferState::Uploading,
            TransferState::Downloading => sdk::TransferState::Downloading,
            TransferState::Ready => sdk::TransferState::Ready,
            TransferState::Failed => sdk::TransferState::Failed,
        }
    }
}

impl From<sdk::AttachmentView> for AttachmentView {
    fn from(a: sdk::AttachmentView) -> Self {
        Self {
            id: a.id,
            kind: a.kind.into(),
            mime: a.mime,
            name: a.name,
            size: a.size,
            width: a.width,
            height: a.height,
            duration_ms: a.duration_ms,
            waveform: a.waveform,
            state: a.state.into(),
            done: a.done,
            total: a.total,
        }
    }
}

impl From<AttachmentView> for sdk::AttachmentView {
    fn from(a: AttachmentView) -> Self {
        Self {
            id: a.id,
            kind: a.kind.into(),
            mime: a.mime,
            name: a.name,
            size: a.size,
            width: a.width,
            height: a.height,
            duration_ms: a.duration_ms,
            waveform: a.waveform,
            state: a.state.into(),
            done: a.done,
            total: a.total,
        }
    }
}

impl From<AttachmentDraft> for sdk::AttachmentDraft {
    fn from(d: AttachmentDraft) -> Self {
        Self {
            kind: Some(d.kind.into()),
            mime: d.mime,
            name: d.name,
            bytes: d.bytes,
            width: d.width,
            height: d.height,
            duration_ms: d.duration_ms,
            waveform: d.waveform,
            thumbnail: d.thumbnail,
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl BuccanetClient {
    /// Keeps the bytes of attachments in files under `path`, a folder the app owns. Call it once
    /// at startup, before `run`.
    pub fn set_media_dir(&self, path: String) {
        self.client.set_media_store(Arc::new(sdk::media_store::FileStore::new(path)));
    }

    /// Keeps the attachments and puts the message that carries them in the outbox, with `caption`
    /// as its text, which may be empty.
    pub async fn queue_media(
        &self,
        room_id: String,
        caption: String,
        drafts: Vec<AttachmentDraft>,
        reply_to: Option<String>,
    ) -> Result<ChatMessage, BuccanetError> {
        let drafts = drafts.into_iter().map(Into::into).collect();
        Ok(self.client.queue_media(&room_id, &caption, drafts, reply_to).await?.into())
    }

    /// Stops sending an attachment; `resume_upload` carries on where it stopped.
    pub async fn cancel_upload(&self, room_id: String, attachment_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.cancel_upload(&room_id, &attachment_id).await?)
    }

    /// Sends a stopped or failed attachment again, from its first chunk not sent.
    pub async fn resume_upload(&self, room_id: String, attachment_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.resume_upload(&room_id, &attachment_id).await?)
    }

    /// The bytes of an attachment this device holds, whole.
    pub async fn media(&self, attachment_id: String) -> Option<Vec<u8>> {
        self.client.media(&attachment_id).await
    }

    /// The thumbnail of an attachment.
    pub async fn media_thumbnail(&self, attachment_id: String) -> Option<Vec<u8>> {
        self.client.media_thumbnail(&attachment_id).await
    }
}

/// The largest attachment a message carries, in bytes; apps check a picked file against it
/// before preparing it.
#[uniffi::export]
pub fn attachment_max_bytes() -> u64 {
    buccanet_sdk::ATTACHMENT_MAX_BYTES
}
