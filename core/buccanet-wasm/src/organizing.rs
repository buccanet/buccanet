//! How the person organizes rooms and finds messages from the web app: pinned, archived, marked
//! unread, locked rooms, lists, and search.

use wasm_bindgen::prelude::*;

use crate::{BuccanetClient, JsResult, sdk_error, to_js};

#[wasm_bindgen]
impl BuccanetClient {
    /// Pins a room to the top of the list on each of the person's devices, or unpins it.
    #[wasm_bindgen(js_name = setRoomPinned)]
    pub async fn set_room_pinned(&self, room_id: String, pinned: bool) -> JsResult<()> {
        self.client.set_room_pinned(&room_id, pinned).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = setArchived)]
    pub async fn set_archived(&self, room_id: String, archived: bool) -> JsResult<()> {
        self.client.set_archived(&room_id, archived).await.map_err(sdk_error)
    }

    /// Whether archived rooms stay archived when a message arrives.
    #[wasm_bindgen(js_name = setKeepArchived)]
    pub async fn set_keep_archived(&self, keep: bool) -> JsResult<()> {
        self.client.set_keep_archived(keep).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = setMarkedUnread)]
    pub async fn set_marked_unread(&self, room_id: String, unread: bool) -> JsResult<()> {
        self.client.set_marked_unread(&room_id, unread).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = setRoomLocked)]
    pub async fn set_room_locked(&self, room_id: String, locked: bool) -> JsResult<()> {
        self.client.set_room_locked(&room_id, locked).await.map_err(sdk_error)
    }

    /// The lists a room belongs to, by id.
    #[wasm_bindgen(js_name = setRoomLists)]
    pub async fn set_room_lists(&self, room_id: String, lists: Vec<String>) -> JsResult<()> {
        self.client.set_room_lists(&room_id, lists).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = createList)]
    pub async fn create_list(&self, name: String) -> JsResult<JsValue> {
        to_js(&self.client.create_list(&name).await.map_err(sdk_error)?)
    }

    #[wasm_bindgen(js_name = renameList)]
    pub async fn rename_list(&self, id: String, name: String) -> JsResult<()> {
        self.client.rename_list(&id, &name).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = deleteList)]
    pub async fn delete_list(&self, id: String) -> JsResult<()> {
        self.client.delete_list(&id).await.map_err(sdk_error)
    }

    pub async fn lists(&self) -> JsResult<JsValue> {
        to_js(&self.client.lists().await)
    }

    /// Rooms, contacts and messages that match, ignoring case and accents; ranges are in UTF-16
    /// code units, as JavaScript strings count.
    pub async fn search(&self, query: String) -> JsResult<JsValue> {
        to_js(&self.client.search(&query).await)
    }

    /// The messages of one room that match, oldest first.
    #[wasm_bindgen(js_name = searchRoom)]
    pub async fn search_room(&self, room_id: String, query: String) -> JsResult<JsValue> {
        to_js(&self.client.search_room(&room_id, &query).await.map_err(sdk_error)?)
    }

    /// The messages holding `kind` (`media`, `files`, `voice`, `links` or `polls`) that match
    /// `query` across every room, newest first; an empty query lists every message of that kind.
    #[wasm_bindgen(js_name = searchKind)]
    pub async fn search_kind(&self, query: String, kind: JsValue) -> JsResult<JsValue> {
        to_js(&self.client.search_kind(&query, crate::from_js(kind)?).await)
    }

    /// The id of the first message at or after `atMs`, else the last one before it.
    #[wasm_bindgen(js_name = messageNear)]
    pub async fn message_near(&self, room_id: String, at_ms: f64) -> JsResult<Option<String>> {
        self.client.message_near(&room_id, at_ms as u64).await.map_err(sdk_error)
    }
}
