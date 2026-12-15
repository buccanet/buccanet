//! The files of a message's attachments in the wakes an agent reads. Chunks follow their text,
//! so a message usually wakes the agent while its attachments are still downloading: its wake
//! says so, and a second wake gives each file's path once it has landed. Both go through the
//! merge window of `next_batch`, so an attachment that lands within it reaches the agent in the
//! same prompt as its text, and a slow one never holds the text back.

use std::collections::HashSet;
use std::path::Path;

use buccanet_agent::Wake;
use buccanet_sdk::{AttachmentView, ChatMessage, Client, TransferState};

use crate::attachment_files::AttachmentFiles;

/// The attachments of messages that woke the agent before they landed.
pub struct Landings {
    files: AttachmentFiles,
    waiting: HashSet<String>,
}

fn landed(attachment: &AttachmentView) -> bool {
    matches!(attachment.state, TransferState::Ready | TransferState::Failed)
}

impl Landings {
    pub fn new(profile_dir: &Path) -> Self {
        Self { files: AttachmentFiles::new(profile_dir), waiting: HashSet::new() }
    }

    /// The wake of a message, with the files of the attachments already here; the others are
    /// watched until they land.
    pub async fn message(&mut self, client: &Client, message: &ChatMessage) -> Wake {
        let paths = self.files.paths(client, std::slice::from_ref(message)).await;
        let pending = message.attachments.iter().filter(|attachment| !landed(attachment));
        self.waiting.extend(pending.map(|attachment| attachment.id.clone()));
        Wake::message(message, room_title(client, message).await, &client.device_id(), &paths)
    }

    /// The wake that gives the files of watched attachments of `message` that landed, if any.
    pub async fn landed(&mut self, client: &Client, message: &ChatMessage) -> Option<Wake> {
        let arrived: Vec<AttachmentView> =
            message.attachments.iter().filter(|attachment| landed(attachment) && self.waiting.remove(&attachment.id)).cloned().collect();
        if arrived.is_empty() {
            return None;
        }
        let message = ChatMessage { attachments: arrived, ..message.clone() };
        let paths = self.files.paths(client, std::slice::from_ref(&message)).await;
        Some(Wake::attachments_ready(&message, room_title(client, &message).await, &paths))
    }
}

async fn room_title(client: &Client, message: &ChatMessage) -> Option<String> {
    client.room(&message.room_id).await.ok().and_then(|room| room.title)
}
