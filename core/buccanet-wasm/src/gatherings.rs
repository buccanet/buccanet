//! Polls, events, room settings, room photos and safety numbers in the web app.

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;

use crate::{BuccanetClient, JsResult, from_js, sdk_error, to_js};

#[wasm_bindgen]
impl BuccanetClient {
    /// Asks a poll of 2 to 12 options.
    #[wasm_bindgen(js_name = queuePoll)]
    pub async fn queue_poll(&self, room_id: String, question: String, options: Vec<String>, multiple: bool) -> JsResult<JsValue> {
        to_js(&self.client.queue_poll(&room_id, &question, options, multiple).await.map_err(sdk_error)?)
    }

    /// Asks a poll whose answers stop at `closesAtMs`, in milliseconds since the epoch.
    #[wasm_bindgen(js_name = queuePollClosing)]
    pub async fn queue_poll_closing(
        &self,
        room_id: String,
        question: String,
        options: Vec<String>,
        multiple: bool,
        closes_at_ms: Option<f64>,
    ) -> JsResult<JsValue> {
        let closes_at_ms = closes_at_ms.map(|ms| ms as u64);
        to_js(&self.client.queue_poll_closing(&room_id, &question, options, multiple, closes_at_ms).await.map_err(sdk_error)?)
    }

    /// Gives a poll this person asked a new question, within the edit window; answers still count.
    #[wasm_bindgen(js_name = editPoll)]
    pub async fn edit_poll(&self, room_id: String, message_id: String, question: String) -> JsResult<JsValue> {
        to_js(&self.client.edit_poll(&room_id, &message_id, &question).await.map_err(sdk_error)?)
    }

    /// Proposes an event `{title, startsAt, endsAt?, location?, description?}`.
    #[wasm_bindgen(js_name = queueEvent)]
    pub async fn queue_event(&self, room_id: String, event: JsValue) -> JsResult<JsValue> {
        to_js(&self.client.queue_event(&room_id, from_js(event)?).await.map_err(sdk_error)?)
    }

    /// Answers a poll with the indexes chosen; none takes the answer back.
    pub async fn vote(&self, room_id: String, message_id: String, choices: Vec<u32>) -> JsResult<JsValue> {
        to_js(&self.client.vote(&room_id, &message_id, choices).await.map_err(sdk_error)?)
    }

    #[wasm_bindgen(js_name = closePoll)]
    pub async fn close_poll(&self, room_id: String, message_id: String) -> JsResult<JsValue> {
        to_js(&self.client.close_poll(&room_id, &message_id).await.map_err(sdk_error)?)
    }

    /// Answers an event: `going`, `maybe`, `declined` or `none`.
    pub async fn rsvp(&self, room_id: String, message_id: String, answer: JsValue) -> JsResult<JsValue> {
        to_js(&self.client.rsvp(&room_id, &message_id, from_js(answer)?).await.map_err(sdk_error)?)
    }

    #[wasm_bindgen(js_name = updateEvent)]
    pub async fn update_event(&self, room_id: String, message_id: String, event: JsValue) -> JsResult<JsValue> {
        to_js(&self.client.update_event(&room_id, &message_id, from_js(event)?).await.map_err(sdk_error)?)
    }

    /// Changes a room's settings as its admin:
    /// `{adminsOnly?, disappearingSecs?, shareHistory?, approval?, maxMembers?, agentBurst?}`.
    #[wasm_bindgen(js_name = setRoomSettings)]
    pub async fn set_room_settings(&self, room_id: String, edit: JsValue) -> JsResult<JsValue> {
        to_js(&self.client.set_room_settings(&room_id, from_js(edit)?).await.map_err(sdk_error)?)
    }

    /// Creates a group from `{title, description?, photo?, policy?, settings?, persons?}`, the
    /// photo in unpadded URL safe base64, and invites its persons.
    #[wasm_bindgen(js_name = createGroup)]
    pub async fn create_group(&self, draft: JsValue) -> JsResult<JsValue> {
        to_js(&self.client.create_group(from_js(draft)?).await.map_err(sdk_error)?)
    }

    #[wasm_bindgen(js_name = setRoomDescription)]
    pub async fn set_room_description(&self, room_id: String, description: String) -> JsResult<JsValue> {
        to_js(&self.client.set_room_description(&room_id, &description).await.map_err(sdk_error)?)
    }

    /// Sets a room's photo, a JPEG, PNG or WebP of 64 KB at most; empty removes it.
    #[wasm_bindgen(js_name = setRoomPhoto)]
    pub async fn set_room_photo(&self, room_id: String, bytes: Uint8Array) -> JsResult<JsValue> {
        to_js(&self.client.set_room_photo(&room_id, bytes.to_vec()).await.map_err(sdk_error)?)
    }

    #[wasm_bindgen(js_name = roomPhoto)]
    pub async fn room_photo(&self, room_id: String) -> JsResult<Option<Uint8Array>> {
        let photo = self.client.room_photo(&room_id).await.map_err(sdk_error)?;
        Ok(photo.map(|bytes| Uint8Array::from(bytes.as_slice())))
    }

    /// The 60 digit safety number of this device and another member's.
    #[wasm_bindgen(js_name = safetyNumber)]
    pub async fn safety_number(&self, device_id: String) -> JsResult<String> {
        self.client.safety_number(&device_id).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = setVerified)]
    pub async fn set_verified(&self, device_id: String, verified: bool) -> JsResult<()> {
        self.client.set_verified(&device_id, verified).await.map_err(sdk_error)
    }

    /// The messages of a room that hold `kind` (`media`, `files`, `voice`, `links`, `polls`),
    /// newest first, for its details screen.
    #[wasm_bindgen(js_name = sharedInRoom)]
    pub async fn shared_in_room(&self, room_id: String, kind: JsValue) -> JsResult<JsValue> {
        to_js(&self.client.shared_in_room(&room_id, from_js(kind)?).await.map_err(sdk_error)?)
    }

    /// The links this device made for a room that still work, newest first.
    #[wasm_bindgen(js_name = inviteLinks)]
    pub async fn invite_links(&self, room_id: String) -> JsResult<JsValue> {
        to_js(&self.client.invite_links(&room_id).await.map_err(sdk_error)?)
    }

    /// Revokes a link of the room as its admin.
    #[wasm_bindgen(js_name = revokeInvite)]
    pub async fn revoke_invite(&self, room_id: String, invite_id: String) -> JsResult<()> {
        self.client.revoke_invite(&room_id, &invite_id).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = keepArchived)]
    pub async fn keep_archived(&self) -> bool {
        self.client.keep_archived().await
    }
}
