//! Reading and writing in a room from the web app: history pages, drafts, the outbox, read
//! positions and typing.

use wasm_bindgen::prelude::*;

use crate::{BuccanetClient, JsResult, sdk_error, to_js};

#[wasm_bindgen]
impl BuccanetClient {
    /// Sends a text and resolves once the relay took it. A device registered as an agent throws
    /// on a text shaped like a key.
    #[wasm_bindgen(js_name = sendText)]
    pub async fn send_text(&self, room_id: String, text: String) -> JsResult<JsValue> {
        to_js(&self.client.send_text(&room_id, &text).await.map_err(sdk_error)?)
    }

    /// Puts a text in the outbox and returns it at once as pending; `outgoing` events follow it.
    #[wasm_bindgen(js_name = queueText)]
    pub async fn queue_text(&self, room_id: String, text: String) -> JsResult<JsValue> {
        to_js(&self.client.queue_text(&room_id, &text).await.map_err(sdk_error)?)
    }

    /// The pending and failed messages of a room, in the order they were written.
    pub async fn outbox(&self, room_id: String) -> JsResult<JsValue> {
        to_js(&self.client.outbox(&room_id).await.map_err(sdk_error)?)
    }

    /// Sends a failed or postponed message again, now.
    #[wasm_bindgen(js_name = retryMessage)]
    pub async fn retry_message(&self, room_id: String, message_id: String) -> JsResult<JsValue> {
        to_js(&self.client.retry_message(&room_id, &message_id).await.map_err(sdk_error)?)
    }

    /// Takes a message out of the outbox without sending it.
    #[wasm_bindgen(js_name = discardMessage)]
    pub async fn discard_message(&self, room_id: String, message_id: String) -> JsResult<()> {
        self.client.discard_message(&room_id, &message_id).await.map_err(sdk_error)
    }

    /// Up to `limit` messages before `beforeSeq`, or the newest when it is undefined, oldest first,
    /// with `moreBefore`.
    #[wasm_bindgen(js_name = messagesPage)]
    pub async fn messages_page(&self, room_id: String, before_seq: Option<f64>, limit: u32) -> JsResult<JsValue> {
        to_js(&self.client.messages_page(&room_id, before_seq.map(|seq| seq as u64), limit).await.map_err(sdk_error)?)
    }

    /// The message of `messageId` with up to `radius` messages on each side, or undefined.
    #[wasm_bindgen(js_name = messageWindow)]
    pub async fn message_window(&self, room_id: String, message_id: String, radius: u32) -> JsResult<JsValue> {
        to_js(&self.client.message_window(&room_id, &message_id, radius).await.map_err(sdk_error)?)
    }

    /// Keeps the room's draft as written and the id of the message it answers; a blank text clears
    /// the text and no id the reply. Call it at a measured pace, and when a reply is picked or dropped.
    #[wasm_bindgen(js_name = setDraft)]
    pub async fn set_draft(&self, room_id: String, text: String, reply_to: Option<String>) -> JsResult<()> {
        self.client.set_draft(&room_id, &text, reply_to.as_deref()).await.map_err(sdk_error)
    }

    /// Records that the person read a room up to `seq`; returns the room with its unread count.
    #[wasm_bindgen(js_name = markRead)]
    pub async fn mark_read(&self, room_id: String, seq: f64) -> JsResult<JsValue> {
        to_js(&self.client.mark_read(&room_id, seq as u64).await.map_err(sdk_error)?)
    }

    /// Call on each change of the draft: true while the person types, false once sent or cleared.
    #[wasm_bindgen(js_name = setTyping)]
    pub async fn set_typing(&self, room_id: String, active: bool) -> JsResult<()> {
        self.client.set_typing(&room_id, active).await.map_err(sdk_error)
    }

    /// Tells a room that the person records a voice message, or stopped.
    #[wasm_bindgen(js_name = setRecording)]
    pub async fn set_recording(&self, room_id: String, active: bool) -> JsResult<()> {
        self.client.set_recording(&room_id, active).await.map_err(sdk_error)
    }
}
