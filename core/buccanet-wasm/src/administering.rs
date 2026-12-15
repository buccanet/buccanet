//! Running a room from the web app: join requests, the room's name and rules, its admins and
//! members, and leaving it, with the admin role handed over when this device holds it alone.

use wasm_bindgen::prelude::*;

use crate::{BuccanetClient, JsResult, sdk_error, to_js};

#[wasm_bindgen]
impl BuccanetClient {
    #[wasm_bindgen(js_name = pendingRequests)]
    pub async fn pending_requests(&self, room_id: String) -> JsResult<JsValue> {
        to_js(&self.client.pending_requests(&room_id).await.map_err(sdk_error)?)
    }

    pub async fn approve(&self, room_id: String, request_id: String) -> JsResult<()> {
        self.client.approve(&room_id, &request_id).await.map_err(sdk_error)
    }

    pub async fn reject(&self, room_id: String, request_id: String) -> JsResult<()> {
        self.client.reject(&room_id, &request_id).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = renameRoom)]
    pub async fn rename_room(&self, room_id: String, title: String) -> JsResult<JsValue> {
        let room = self.client.rename_room(&room_id, &title).await.map_err(sdk_error)?;
        to_js(&room)
    }

    #[wasm_bindgen(js_name = setRoomRules)]
    pub async fn set_room_rules(&self, room_id: String, text: String) -> JsResult<JsValue> {
        let room = self.client.set_room_rules(&room_id, &text).await.map_err(sdk_error)?;
        to_js(&room)
    }

    #[wasm_bindgen(js_name = leaveRoom)]
    pub async fn leave_room(&self, room_id: String) -> JsResult<()> {
        self.client.leave_room(&room_id).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = setAdmin)]
    pub async fn set_admin(&self, room_id: String, device_id: String, admin: bool) -> JsResult<JsValue> {
        let room = self.client.set_admin(&room_id, &device_id, admin).await.map_err(sdk_error)?;
        to_js(&room)
    }

    #[wasm_bindgen(js_name = removeMember)]
    pub async fn remove_member(&self, room_id: String, device_id: String) -> JsResult<()> {
        self.client.remove_member(&room_id, &device_id).await.map_err(sdk_error)
    }

    /// Leaves a room this device alone administers, handing the role to `successorDeviceId`
    /// first, so they act as admin once this device is gone; `leaveRoom` answers `last_admin`.
    #[wasm_bindgen(js_name = leaveRoomHandingOver)]
    pub async fn leave_room_handing_over(&self, room_id: String, successor_device_id: String) -> JsResult<()> {
        self.client.leave_room_handing_over(&room_id, &successor_device_id).await.map_err(sdk_error)
    }
}
