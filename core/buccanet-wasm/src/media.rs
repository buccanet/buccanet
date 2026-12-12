//! Photos, videos, voice messages and files in the web app. The page hands a media store whose
//! `put(key, bytes)`, `get(key)` and `delete(key)` return promises, kept in IndexedDB, and drafts
//! as plain objects with their bytes in `Uint8Array`s.

use std::sync::Arc;

use buccanet_sdk::media_store::{MediaStore, StoreFuture};
use buccanet_sdk::{AttachmentDraft, AttachmentKind};
use js_sys::{Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use crate::{BuccanetClient, JsResult, from_js, js_error, sdk_error, to_js};

/// The page's store, reached through the three functions of the object it handed over.
struct JsMediaStore {
    store: JsValue,
}

// The browser runs this module on one thread; the SDK's Send bounds are never exercised across threads.
unsafe impl Send for JsMediaStore {}
unsafe impl Sync for JsMediaStore {}

impl JsMediaStore {
    /// Calls one of the store's functions and waits for its promise.
    async fn call(&self, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
        let function: Function = Reflect::get(&self.store, &JsValue::from_str(name))?.dyn_into()?;
        let returned = match args {
            [key] => function.call1(&self.store, key)?,
            [key, bytes] => function.call2(&self.store, key, bytes)?,
            _ => function.call0(&self.store)?,
        };
        JsFuture::from(Promise::resolve(&returned)).await
    }
}

impl MediaStore for JsMediaStore {
    fn put<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> StoreFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let args = [JsValue::from_str(key), Uint8Array::from(bytes.as_slice()).into()];
            self.call("put", &args).await.map(|_| ()).map_err(|error| format!("{error:?}"))
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> StoreFuture<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            let value = self.call("get", &[JsValue::from_str(key)]).await.ok()?;
            value.dyn_into::<Uint8Array>().ok().map(|bytes| bytes.to_vec())
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> StoreFuture<'a, ()> {
        Box::pin(async move {
            let _ = self.call("delete", &[JsValue::from_str(key)]).await;
        })
    }
}

/// A field of a draft, when the page set it.
fn field(draft: &JsValue, name: &str) -> Option<JsValue> {
    Reflect::get(draft, &JsValue::from_str(name)).ok().filter(|value| !value.is_undefined() && !value.is_null())
}

fn bytes(draft: &JsValue, name: &str) -> Vec<u8> {
    field(draft, name).and_then(|value| value.dyn_into::<Uint8Array>().ok()).map(|bytes| bytes.to_vec()).unwrap_or_default()
}

fn number(draft: &JsValue, name: &str) -> Option<f64> {
    field(draft, name).and_then(|value| value.as_f64())
}

/// A draft from the page: `{kind, mime, name?, bytes, width?, height?, durationMs?, waveform?, thumbnail?}`.
fn draft_of(draft: &JsValue) -> JsResult<AttachmentDraft> {
    let kind: AttachmentKind = from_js(field(draft, "kind").ok_or_else(|| js_error("a draft names its kind"))?)?;
    Ok(AttachmentDraft {
        kind: Some(kind),
        mime: field(draft, "mime").and_then(|value| value.as_string()).unwrap_or_default(),
        name: field(draft, "name").and_then(|value| value.as_string()),
        bytes: bytes(draft, "bytes"),
        width: number(draft, "width").map(|value| value as u32),
        height: number(draft, "height").map(|value| value as u32),
        duration_ms: number(draft, "durationMs").map(|value| value as u64),
        waveform: bytes(draft, "waveform"),
        thumbnail: bytes(draft, "thumbnail"),
    })
}

#[wasm_bindgen]
impl BuccanetClient {
    /// Keeps the bytes of attachments in the page's store; call it once at startup, before `run`.
    #[wasm_bindgen(js_name = setMediaStore)]
    pub fn set_media_store(&self, store: JsValue) {
        self.client.set_media_store(Arc::new(JsMediaStore { store }));
    }

    /// Keeps the attachments and puts the message that carries them in the outbox, with `caption`
    /// as its text, which may be empty.
    #[wasm_bindgen(js_name = queueMedia)]
    pub async fn queue_media(&self, room_id: String, caption: String, drafts: Vec<JsValue>, reply_to: Option<String>) -> JsResult<JsValue> {
        let drafts = drafts.iter().map(draft_of).collect::<JsResult<Vec<_>>>()?;
        to_js(&self.client.queue_media(&room_id, &caption, drafts, reply_to).await.map_err(sdk_error)?)
    }

    /// Stops sending an attachment; `resumeUpload` carries on where it stopped.
    #[wasm_bindgen(js_name = cancelUpload)]
    pub async fn cancel_upload(&self, room_id: String, attachment_id: String) -> JsResult<()> {
        self.client.cancel_upload(&room_id, &attachment_id).await.map_err(sdk_error)
    }

    /// Sends a stopped or failed attachment again, from its first chunk not sent.
    #[wasm_bindgen(js_name = resumeUpload)]
    pub async fn resume_upload(&self, room_id: String, attachment_id: String) -> JsResult<()> {
        self.client.resume_upload(&room_id, &attachment_id).await.map_err(sdk_error)
    }

    /// The bytes of an attachment this device holds, whole, or undefined.
    pub async fn media(&self, attachment_id: String) -> Option<Uint8Array> {
        self.client.media(&attachment_id).await.map(|bytes| Uint8Array::from(bytes.as_slice()))
    }

    /// The thumbnail of an attachment, or undefined.
    #[wasm_bindgen(js_name = mediaThumbnail)]
    pub async fn media_thumbnail(&self, attachment_id: String) -> Option<Uint8Array> {
        self.client.media_thumbnail(&attachment_id).await.map(|bytes| Uint8Array::from(bytes.as_slice()))
    }
}

/// The largest attachment a message carries, in bytes; the app checks a picked file against it
/// before preparing it.
#[wasm_bindgen(js_name = attachmentMaxBytes)]
pub fn attachment_max_bytes() -> f64 {
    buccanet_sdk::ATTACHMENT_MAX_BYTES as f64
}
