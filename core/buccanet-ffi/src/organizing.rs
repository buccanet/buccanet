//! How the person organizes rooms and finds messages, as foreign languages call it: pinned,
//! archived, marked unread, locked rooms, lists, and search.

use buccanet_sdk as sdk;

use crate::messages::ChatMessage;
use crate::people::Contact;
use crate::types::RoomInfo;
use crate::{BuccanetClient, BuccanetError};

/// A list of rooms the person made, such as Work or Family.
#[derive(Debug, Clone, uniffi::Record)]
pub struct ChatList {
    pub id: String,
    pub name: String,
}

impl From<sdk::ChatList> for ChatList {
    fn from(list: sdk::ChatList) -> Self {
        Self { id: list.id, name: list.name }
    }
}

/// Where a text matched, in UTF-16 code units, end excluded.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct TextRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct SearchHit {
    pub message: ChatMessage,
    pub ranges: Vec<TextRange>,
}

/// Rooms, contacts, then messages newest first.
#[derive(Debug, Clone, uniffi::Record)]
pub struct SearchResults {
    pub rooms: Vec<RoomInfo>,
    pub contacts: Vec<Contact>,
    pub messages: Vec<SearchHit>,
}

impl From<sdk::SearchHit> for SearchHit {
    fn from(hit: sdk::SearchHit) -> Self {
        let ranges = hit.ranges.into_iter().map(|range| TextRange { start: range.start, end: range.end }).collect();
        Self { message: hit.message.into(), ranges }
    }
}

impl From<sdk::SearchResults> for SearchResults {
    fn from(results: sdk::SearchResults) -> Self {
        Self {
            rooms: results.rooms.into_iter().map(Into::into).collect(),
            contacts: results.contacts.into_iter().map(Into::into).collect(),
            messages: results.messages.into_iter().map(Into::into).collect(),
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl BuccanetClient {
    /// Pins a room to the top of the list on each of the person's devices, or unpins it.
    pub async fn set_room_pinned(&self, room_id: String, pinned: bool) -> Result<(), BuccanetError> {
        Ok(self.client.set_room_pinned(&room_id, pinned).await?)
    }

    /// Archives a room out of the main list, or brings it back.
    pub async fn set_archived(&self, room_id: String, archived: bool) -> Result<(), BuccanetError> {
        Ok(self.client.set_archived(&room_id, archived).await?)
    }

    /// Whether archived rooms stay archived when a message arrives.
    pub async fn set_keep_archived(&self, keep: bool) -> Result<(), BuccanetError> {
        Ok(self.client.set_keep_archived(keep).await?)
    }

    /// Marks a room unread as a reminder, or takes the mark off.
    pub async fn set_marked_unread(&self, room_id: String, unread: bool) -> Result<(), BuccanetError> {
        Ok(self.client.set_marked_unread(&room_id, unread).await?)
    }

    /// Locks a room behind the device's own unlock, or opens it.
    pub async fn set_room_locked(&self, room_id: String, locked: bool) -> Result<(), BuccanetError> {
        Ok(self.client.set_room_locked(&room_id, locked).await?)
    }

    /// The lists a room belongs to, by id.
    pub async fn set_room_lists(&self, room_id: String, lists: Vec<String>) -> Result<(), BuccanetError> {
        Ok(self.client.set_room_lists(&room_id, lists).await?)
    }

    pub async fn create_list(&self, name: String) -> Result<ChatList, BuccanetError> {
        Ok(self.client.create_list(&name).await?.into())
    }

    pub async fn rename_list(&self, id: String, name: String) -> Result<(), BuccanetError> {
        Ok(self.client.rename_list(&id, &name).await?)
    }

    pub async fn delete_list(&self, id: String) -> Result<(), BuccanetError> {
        Ok(self.client.delete_list(&id).await?)
    }

    pub async fn lists(&self) -> Vec<ChatList> {
        self.client.lists().await.into_iter().map(Into::into).collect()
    }

    /// Rooms, contacts and messages that match, ignoring case and accents.
    pub async fn search(&self, query: String) -> SearchResults {
        self.client.search(&query).await.into()
    }

    /// The messages of one room that match, oldest first.
    pub async fn search_room(&self, room_id: String, query: String) -> Result<Vec<SearchHit>, BuccanetError> {
        Ok(self.client.search_room(&room_id, &query).await?.into_iter().map(Into::into).collect())
    }

    /// The messages holding `kind` that match `query` across every room, newest first; an empty
    /// query lists every message of that kind.
    pub async fn search_kind(&self, query: String, kind: crate::gatherings::SharedKind) -> Vec<SearchHit> {
        self.client.search_kind(&query, kind.into()).await.into_iter().map(Into::into).collect()
    }

    /// The id of the first message at or after `at_ms`, else the last one before it.
    pub async fn message_near(&self, room_id: String, at_ms: u64) -> Result<Option<String>, BuccanetError> {
        Ok(self.client.message_near(&room_id, at_ms).await?)
    }
}
