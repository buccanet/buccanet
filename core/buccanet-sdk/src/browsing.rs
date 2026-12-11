//! Reading a room's history a page at a time: the newest page when a room opens, the page
//! before as the person scrolls up, and the page around one message to jump to it. Older pages
//! come from the media store (`cold.rs`) once the saved state no longer holds them.

use crate::client::Client;
use crate::error::SdkError;
use crate::events::ChatMessage;
use crate::time::now_ms;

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
        let limit = (limit as usize).clamp(1, PAGE_MAX);
        let before = before_seq.unwrap_or(u64::MAX);
        let (mut found, pages) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let found: Vec<ChatMessage> = room.visible().filter(|message| message.seq < before).cloned().collect();
            let oldest = found.first().map_or(before, |message| message.seq);
            (found, room.pages_before(oldest))
        };
        let mut pages = pages.into_iter();
        while found.len() < limit {
            let Some(page) = pages.next() else { break };
            let mut older = self.cold_messages(&page).await;
            older.retain(|message| message.seq < before);
            older.append(&mut found);
            found = older;
        }
        let start = found.len().saturating_sub(limit);
        let more_before = start > 0 || pages.next().is_some();
        let messages = self.shown(room_id, found.split_off(start)).await?;
        Ok(MessagePage { messages, more_before })
    }

    /// The message of `message_id` with up to `radius` messages on each side, oldest first, to
    /// jump to it from a quote, a search or a notification. None when the device no longer holds it.
    pub async fn message_window(&self, room_id: &str, message_id: &str, radius: u32) -> Result<Option<MessagePage>, SdkError> {
        let (held, pages) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            (room.visible().cloned().collect::<Vec<_>>(), room.pages_before(u64::MAX))
        };
        let mut around = held;
        let mut pages = pages.into_iter();
        while !around.iter().any(|message| message.id == message_id) {
            let Some(page) = pages.next() else { return Ok(None) };
            around = self.cold_messages(&page).await;
        }
        let at = around.iter().position(|message| message.id == message_id).unwrap_or(0);
        let radius = (radius as usize).min(PAGE_MAX / 2);
        let (start, end) = (at.saturating_sub(radius), (at + radius + 1).min(around.len()));
        let more_before = start > 0 || pages.next().is_some();
        let messages = self.shown(room_id, around[start..end].to_vec()).await?;
        Ok(Some(MessagePage { messages, more_before }))
    }

    /// Messages as apps show them, past their time and those deleted for the person left out.
    pub(crate) async fn shown(&self, room_id: &str, messages: Vec<ChatMessage>) -> Result<Vec<ChatMessage>, SdkError> {
        let inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let (reached, now) = (room.reached(), now_ms());
        Ok(messages.iter().filter(|message| room.shows(message, now)).map(|message| room.view(message, reached)).collect())
    }
}
