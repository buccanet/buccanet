//! How a room notifies the person, for the web app: its level and the members silenced there.

use wasm_bindgen::prelude::*;

use crate::{BuccanetClient, JsResult, from_js, sdk_error, to_js};

#[wasm_bindgen]
impl BuccanetClient {
    /// Sets how often a room notifies: `every`, `tenMinutes`, `hourly` or `off`.
    #[wasm_bindgen(js_name = setRoomNotifications)]
    pub async fn set_room_notifications(&self, room_id: String, level: JsValue) -> JsResult<()> {
        self.client.set_room_notifications(&room_id, from_js(level)?).await.map_err(sdk_error)
    }

    /// How rooms without a setting of their own notify: `{direct, groups, reactions}`.
    #[wasm_bindgen(js_name = notificationDefaults)]
    pub async fn notification_defaults(&self) -> JsResult<JsValue> {
        to_js(&self.client.notification_defaults().await)
    }

    /// Sets how direct chats and groups notify unless a room has its own setting, and reactions.
    #[wasm_bindgen(js_name = setNotificationDefaults)]
    pub async fn set_notification_defaults(&self, defaults: JsValue) -> JsResult<()> {
        self.client.set_notification_defaults(from_js(defaults)?).await.map_err(sdk_error)
    }

    /// Gives a room back to the setting of its category.
    #[wasm_bindgen(js_name = resetRoomNotifications)]
    pub async fn reset_room_notifications(&self, room_id: String) -> JsResult<()> {
        self.client.reset_room_notifications(&room_id).await.map_err(sdk_error)
    }

    /// Silences a member of a room, named by its device, or hears it again.
    #[wasm_bindgen(js_name = setMemberSilenced)]
    pub async fn set_member_silenced(&self, room_id: String, device_id: String, silenced: bool) -> JsResult<()> {
        self.client.set_member_silenced(&room_id, &device_id, silenced).await.map_err(sdk_error)
    }

    /// Whether a message calls for a notification now; ask before showing each one.
    pub async fn notifies(&self, message: JsValue) -> JsResult<bool> {
        Ok(self.client.notifies(&from_js(message)?).await)
    }
}
