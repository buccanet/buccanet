//! Reading a room's history a page at a time: the newest page when a room opens, the page
//! before as the person scrolls up, and the page around one message to jump to it.

use crate::client::Client;
use crate::error::SdkError;
use crate::events::ChatMessage;

/// The most messages one page holds.
const PAGE_MAX: usize = 200;

/// A page of a room's history, oldest first, and whether older messages remain before it.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagePage {
    pub messages: Vec<ChatMessage>,
    pub more_before: bool,
}

impl Client {
    /// Up to `limit` messages before `before_seq`, or the newest when it is none, oldest first.
    pub async fn messages_page(&self, room_id: &str, before_seq: Option<u64>, limit: u32) -> Result<MessagePage, SdkError> {
        let inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let visible: Vec<&ChatMessage> = room.visible().collect();
        let end = before_seq.map_or(visible.len(), |seq| visible.partition_point(|message| message.seq < seq));
        let start = end.saturating_sub((limit as usize).clamp(1, PAGE_MAX));
        let reached = room.reached();
        let messages = visible[start..end].iter().map(|message| room.view(message, reached)).collect();
        Ok(MessagePage { messages, more_before: start > 0 })
    }

    /// The message of `message_id` with up to `radius` messages on each side, oldest first, to
    /// jump to it from a quote, a search or a notification. None when the device no longer holds it.
    pub async fn message_window(&self, room_id: &str, message_id: &str, radius: u32) -> Result<Option<MessagePage>, SdkError> {
        let inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let visible: Vec<&ChatMessage> = room.visible().collect();
        let Some(at) = visible.iter().position(|message| message.id == message_id) else { return Ok(None) };
        let radius = (radius as usize).min(PAGE_MAX / 2);
        let (start, end) = (at.saturating_sub(radius), (at + radius + 1).min(visible.len()));
        let reached = room.reached();
        let messages = visible[start..end].iter().map(|message| room.view(message, reached)).collect();
        Ok(Some(MessagePage { messages, more_before: start > 0 }))
    }
}
