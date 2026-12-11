//! A room's older history. The saved state keeps a room's latest messages, so saving stays cheap
//! however long the room's past; older messages move in pages of 100 to the device's media
//! store, where history pages, jumps to a message, search and stars read them. Without a media
//! store, as for agents and the command line, the oldest messages are let go instead.

use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::events::ChatMessage;
use crate::room_state::RoomState;

/// Messages a room keeps in the saved state, and how many move to the store at a time.
const HOT_MAX: usize = 400;
const PAGE: usize = 100;

/// A page of older messages in the media store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColdPage {
    pub first_seq: u64,
    pub last_seq: u64,
    pub key: String,
    /// The ids of the page's messages, so a quote knows the device still holds its message.
    #[serde(default)]
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColdHistory {
    /// Pages in the store, oldest first.
    #[serde(default)]
    pub pages: Vec<ColdPage>,
    /// Pages waiting to be written to the store.
    #[serde(default)]
    pub pending: Vec<Vec<ChatMessage>>,
}

impl RoomState {
    /// Moves the oldest messages out of the saved state once the room holds too many.
    pub fn cool(&mut self) {
        while self.messages.len() > HOT_MAX {
            let page: Vec<ChatMessage> = self.messages.drain(..PAGE).collect();
            self.cold.pending.push(page);
        }
    }

    /// True when an older page holds the message of `id`.
    pub fn holds_cold(&self, id: &str) -> bool {
        self.cold.pages.iter().any(|page| page.ids.iter().any(|held| held == id))
    }

    /// The pages older than `before_seq`, newest first.
    pub fn pages_before(&self, before_seq: u64) -> Vec<ColdPage> {
        self.cold.pages.iter().rev().filter(|page| page.first_seq < before_seq).cloned().collect()
    }
}

impl Client {
    /// Writes the pages waiting in every room to the media store, or lets them go without one.
    pub(crate) async fn write_cold_pages(&self) {
        let waiting: Vec<(String, Vec<Vec<ChatMessage>>)> = {
            let mut inner = self.inner.lock().await;
            let rooms = inner.state.rooms.values_mut().filter(|room| !room.cold.pending.is_empty());
            rooms.map(|room| (room.room_id.clone(), std::mem::take(&mut room.cold.pending))).collect()
        };
        if waiting.is_empty() {
            return;
        }
        let store = self.media_store().ok();
        let mut written = Vec::new();
        for (room_id, pages) in waiting {
            for page in pages {
                let (Some(first), Some(last)) = (page.first(), page.last()) else { continue };
                let key = format!("history/{room_id}/{}", first.seq);
                let ids = page.iter().map(|message| message.id.clone()).collect();
                let cold = ColdPage { first_seq: first.seq, last_seq: last.seq, key: key.clone(), ids };
                let Some(store) = &store else { continue };
                let kept = match serde_json::to_vec(&page) {
                    Ok(bytes) => store.put(&key, bytes).await.is_ok(),
                    Err(_) => false,
                };
                if kept {
                    written.push((room_id.clone(), cold));
                } else {
                    tracing::warn!("room {room_id}: a page of history could not be kept");
                }
            }
        }
        let mut inner = self.inner.lock().await;
        for (room_id, page) in written {
            if let Some(room) = inner.state.rooms.get_mut(&room_id) {
                room.cold.pages.push(page);
            }
        }
        self.persist(&inner);
    }

    /// The messages of an older page, oldest first; none when the store lost it.
    pub(crate) async fn cold_messages(&self, page: &ColdPage) -> Vec<ChatMessage> {
        let Ok(store) = self.media_store() else { return Vec::new() };
        let bytes = store.get(&page.key).await.unwrap_or_default();
        serde_json::from_slice(&bytes).unwrap_or_default()
    }

    /// Every older message of a room, oldest first, for search and stars.
    pub(crate) async fn all_cold_messages(&self, pages: &[ColdPage]) -> Vec<ChatMessage> {
        let mut messages = Vec::new();
        for page in pages.iter().rev() {
            let mut older = self.cold_messages(page).await;
            older.append(&mut messages);
            messages = older;
        }
        messages
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room_state::tests::room;

    #[test]
    fn a_long_room_keeps_its_latest_messages_and_sets_the_oldest_aside_in_pages() {
        let mut room = room();
        for seq in 1..=450 {
            room.store_message(ChatMessage { id: format!("seq-{seq}"), seq, ..ChatMessage::default() });
        }
        assert_eq!(room.messages.len(), 350);
        assert_eq!(room.messages[0].seq, 101);
        assert_eq!(room.cold.pending.len(), 1);
        assert_eq!((room.cold.pending[0][0].seq, room.cold.pending[0][99].seq), (1, 100));
    }
}
