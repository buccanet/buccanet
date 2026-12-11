//! What a room shared, gathered by kind for its details screen: photos and videos, files, voice
//! messages, links and polls, newest first, from the whole history the device holds.

use buccanet_protocol::media::AttachmentKind;
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::error::SdkError;
use crate::events::ChatMessage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SharedKind {
    /// Photos and videos.
    Media,
    Files,
    Voice,
    Links,
    Polls,
}

/// True when a message holds what `kind` gathers.
pub fn holds(message: &ChatMessage, kind: SharedKind) -> bool {
    let attached = |kinds: &[AttachmentKind]| message.attachments.iter().any(|attachment| kinds.contains(&attachment.kind));
    match kind {
        SharedKind::Media => attached(&[AttachmentKind::Image, AttachmentKind::Video]),
        SharedKind::Files => attached(&[AttachmentKind::File, AttachmentKind::Audio]),
        SharedKind::Voice => attached(&[AttachmentKind::Voice]),
        SharedKind::Links => message.text.split_whitespace().any(|word| word.starts_with("https://") || word.starts_with("http://")),
        SharedKind::Polls => message.poll.is_some(),
    }
}

impl Client {
    /// The messages of a room that hold `kind`, newest first.
    pub async fn shared_in_room(&self, room_id: &str, kind: SharedKind) -> Result<Vec<ChatMessage>, SdkError> {
        let (mut found, pages) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let hot: Vec<ChatMessage> = room.visible().filter(|message| !message.deleted && holds(message, kind)).cloned().collect();
            (hot, room.cold.pages.clone())
        };
        let mut older: Vec<ChatMessage> =
            self.all_cold_messages(&pages).await.into_iter().filter(|message| !message.deleted && holds(message, kind)).collect();
        older.append(&mut found);
        let mut shown = self.shown(room_id, older).await?;
        shown.reverse();
        Ok(shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_count_only_web_addresses() {
        let with = |text: &str| ChatMessage { text: text.into(), ..ChatMessage::default() };
        assert!(holds(&with("see https://buccanet.com now"), SharedKind::Links));
        assert!(!holds(&with("no link here, just www"), SharedKind::Links));
    }
}
