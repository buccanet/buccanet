//! What the person does to a message from the web app, and the details behind it: reply, reply
//! privately, edit, delete, react, pin, star, forward, the actions a message allows, who reacted
//! and how far each member got.

use wasm_bindgen::prelude::*;

use crate::{BuccanetClient, JsResult, sdk_error, to_js};

#[wasm_bindgen]
impl BuccanetClient {
    /// Puts a text that answers `replyTo`, a message of the room, in the outbox.
    #[wasm_bindgen(js_name = queueReply)]
    pub async fn queue_reply(&self, room_id: String, text: String, reply_to: String) -> JsResult<JsValue> {
        to_js(&self.client.queue_reply(&room_id, &text, &reply_to).await.map_err(sdk_error)?)
    }

    /// Answers a message of a room in the direct chat with its author, opened or reused, quoting
    /// it with the room it was posted in. Returns `{ room, message }`: the direct chat and the text.
    #[wasm_bindgen(js_name = replyPrivately)]
    pub async fn reply_privately(&self, room_id: String, message_id: String, text: String) -> JsResult<JsValue> {
        to_js(&self.client.reply_privately(&room_id, &message_id, &text).await.map_err(sdk_error)?)
    }

    /// Opens the direct chat with a message's author with the message quoted in its draft, and
    /// returns that room; send the answer with `queueReply(direct, text, messageId)`.
    #[wasm_bindgen(js_name = openPrivateReply)]
    pub async fn open_private_reply(&self, room_id: String, message_id: String) -> JsResult<JsValue> {
        to_js(&self.client.open_private_reply(&room_id, &message_id).await.map_err(sdk_error)?)
    }

    /// Puts a text with a preview of its first link in the outbox, answering `replyTo` when set.
    /// The preview is `{url, title?, description?, thumbnail?}`, its thumbnail in unpadded URL
    /// safe base64 as messages carry it.
    #[wasm_bindgen(js_name = queueWithPreview)]
    pub async fn queue_with_preview(&self, room_id: String, text: String, reply_to: Option<String>, preview: JsValue) -> JsResult<JsValue> {
        to_js(&self.client.queue_with_preview(&room_id, &text, reply_to, crate::from_js(preview)?).await.map_err(sdk_error)?)
    }

    /// Shares a person in a room as a contact card, which members may add.
    #[wasm_bindgen(js_name = queueContact)]
    pub async fn queue_contact(&self, room_id: String, person_id: String) -> JsResult<JsValue> {
        to_js(&self.client.queue_contact(&room_id, &person_id).await.map_err(sdk_error)?)
    }

    /// Adds the person a message shared as a contact card.
    #[wasm_bindgen(js_name = addSharedContact)]
    pub async fn add_shared_contact(&self, room_id: String, message_id: String) -> JsResult<JsValue> {
        to_js(&self.client.add_shared_contact(&room_id, &message_id).await.map_err(sdk_error)?)
    }

    /// Gives a message of this person a new text, within 15 minutes of writing it.
    #[wasm_bindgen(js_name = editMessage)]
    pub async fn edit_message(&self, room_id: String, message_id: String, text: String) -> JsResult<JsValue> {
        to_js(&self.client.edit_message(&room_id, &message_id, &text).await.map_err(sdk_error)?)
    }

    /// Deletes a message for every member: one of this person's within two days, or any as admin.
    #[wasm_bindgen(js_name = deleteForEveryone)]
    pub async fn delete_for_everyone(&self, room_id: String, message_id: String) -> JsResult<()> {
        self.client.delete_for_everyone(&room_id, &message_id).await.map_err(sdk_error)
    }

    /// Hides a message on this person's devices; `undoDeleteForMe` brings it back.
    #[wasm_bindgen(js_name = deleteForMe)]
    pub async fn delete_for_me(&self, room_id: String, message_id: String) -> JsResult<()> {
        self.client.delete_for_me(&room_id, &message_id).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = undoDeleteForMe)]
    pub async fn undo_delete_for_me(&self, room_id: String, message_id: String) -> JsResult<()> {
        self.client.undo_delete_for_me(&room_id, &message_id).await.map_err(sdk_error)
    }

    /// Reacts with an emoji, replacing this person's reaction; an empty emoji takes it back.
    pub async fn react(&self, room_id: String, message_id: String, emoji: String) -> JsResult<JsValue> {
        to_js(&self.client.react(&room_id, &message_id, &emoji).await.map_err(sdk_error)?)
    }

    /// Pins a message for every member for `durationMs`, at most 30 days; 0 unpins it.
    #[wasm_bindgen(js_name = pinMessage)]
    pub async fn pin_message(&self, room_id: String, message_id: String, duration_ms: f64) -> JsResult<JsValue> {
        to_js(&self.client.pin_message(&room_id, &message_id, duration_ms as u64).await.map_err(sdk_error)?)
    }

    #[wasm_bindgen(js_name = setStarred)]
    pub async fn set_starred(&self, room_id: String, message_id: String, starred: bool) -> JsResult<JsValue> {
        to_js(&self.client.set_starred(&room_id, &message_id, starred).await.map_err(sdk_error)?)
    }

    /// Every starred message this device holds, newest first.
    #[wasm_bindgen(js_name = starredMessages)]
    pub async fn starred_messages(&self) -> JsResult<JsValue> {
        to_js(&self.client.starred_messages().await)
    }

    /// Sends a copy of a message to other rooms, marked forwarded.
    #[wasm_bindgen(js_name = forwardMessage)]
    pub async fn forward_message(&self, room_id: String, message_id: String, to_rooms: Vec<String>) -> JsResult<JsValue> {
        to_js(&self.client.forward_message(&room_id, &message_id, &to_rooms).await.map_err(sdk_error)?)
    }

    /// What the person may do on a message now.
    #[wasm_bindgen(js_name = messageActions)]
    pub async fn message_actions(&self, room_id: String, message_id: String) -> JsResult<JsValue> {
        to_js(&self.client.message_actions(&room_id, &message_id).await.map_err(sdk_error)?)
    }

    /// Who reacted to a message and with what, in the order they reacted.
    pub async fn reactions(&self, room_id: String, message_id: String) -> JsResult<JsValue> {
        to_js(&self.client.reactions(&room_id, &message_id).await.map_err(sdk_error)?)
    }

    /// How far each other member got with a message of this person.
    pub async fn receipts(&self, room_id: String, message_id: String) -> JsResult<JsValue> {
        to_js(&self.client.receipts(&room_id, &message_id).await.map_err(sdk_error)?)
    }
}
