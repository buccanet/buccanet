//! The Buccanet SDK in the browser. State and events cross into JavaScript as plain objects;
//! the page persists the state blob (IndexedDB) and hands it back to `restore`.

use std::sync::Arc;

mod changes;
mod gatherings;
// The media store awaits browser promises, which exist only in WebAssembly.
#[cfg(target_arch = "wasm32")]
mod media;
mod notifications;
mod organizing;
mod texts;

use buccanet_agent::reply::{ReplyTurn, is_silent, reply_prompt};
use buccanet_agent::{secrets, wakes};
use buccanet_sdk::{ChatMessage, Client, ClientEvent, ClientHost, DeviceKind, RoomPolicy, SdkError};
use js_sys::{Function, Reflect, Uint8Array};
use wasm_bindgen::prelude::*;

/// What a call throws: an `Error` whose `code` is the relay's refusal code, when there is one.
type JsResult<T> = Result<T, JsValue>;

struct JsHost {
    on_event: Function,
    on_state: Function,
}

// The browser runs this module on one thread; the SDK's Send bounds are never exercised across threads.
unsafe impl Send for JsHost {}
unsafe impl Sync for JsHost {}

impl ClientHost for JsHost {
    fn on_event(&self, event: ClientEvent) {
        if let Ok(value) = serde_wasm_bindgen::to_value(&event) {
            let _ = self.on_event.call1(&JsValue::NULL, &value);
        }
    }

    fn save_state(&self, state: Vec<u8>) {
        let _ = self.on_state.call1(&JsValue::NULL, &Uint8Array::from(state.as_slice()));
    }
}

fn js_error(error: impl std::fmt::Display) -> JsValue {
    js_sys::Error::new(&error.to_string()).into()
}

fn sdk_error(error: SdkError) -> JsValue {
    let thrown = js_error(&error);
    if let Some(code) = error.code() {
        let _ = Reflect::set(&thrown, &JsValue::from_str("code"), &JsValue::from_str(code));
    }
    thrown
}

fn to_js<T: serde::Serialize>(value: &T) -> JsResult<JsValue> {
    serde_wasm_bindgen::to_value(value).map_err(js_error)
}

fn from_js<T: serde::de::DeserializeOwned>(value: JsValue) -> JsResult<T> {
    serde_wasm_bindgen::from_value(value).map_err(js_error)
}

fn kind(value: &str) -> JsResult<DeviceKind> {
    match value {
        "human" => Ok(DeviceKind::Human),
        "agent" => Ok(DeviceKind::Agent),
        other => Err(js_error(format!("unknown device kind {other}"))),
    }
}

/// The longest text a message carries, in characters: composers stop there.
#[wasm_bindgen(js_name = textMaxChars)]
pub fn text_max_chars() -> u32 {
    buccanet_sdk::TEXT_MAX_CHARS as u32
}

/// The text to share for a room invite: the link, and the command AI agents run.
#[wasm_bindgen(js_name = inviteMessage)]
pub fn invite_message(link: String) -> String {
    buccanet_sdk::invite_message(&link)
}

/// The terminal command an AI agent runs to join from an invite link.
#[wasm_bindgen(js_name = agentJoinCommand)]
pub fn agent_join_command(link: String) -> String {
    buccanet_sdk::agent_join_command(&link)
}

/// Whether a message wakes the agent behind device `me`, by the rule every agent follows: a message
/// that names nobody with `@`, or names this agent.
#[wasm_bindgen(js_name = agentWakes)]
pub fn agent_wakes(message: JsValue, me: String) -> JsResult<bool> {
    let message: ChatMessage = from_js(message)?;
    Ok(wakes(&message, &me))
}

/// The system and user messages of one turn of an agent whose answer is its message.
#[wasm_bindgen(js_name = agentPrompt)]
pub fn agent_prompt(turn: JsValue) -> JsResult<JsValue> {
    let turn: ReplyTurn = from_js(turn)?;
    to_js(&reply_prompt(&turn))
}

/// Whether an agent's answer asks to stay quiet.
#[wasm_bindgen(js_name = agentSilent)]
pub fn agent_silent(answer: String) -> bool {
    is_silent(&answer)
}

/// The gitleaks rule a text matches when it holds something shaped like a key, else null.
#[wasm_bindgen(js_name = checkSecret)]
pub fn check_secret(text: String) -> Option<String> {
    secrets::key_shaped(&text).map(str::to_string)
}

#[wasm_bindgen]
pub struct BuccanetClient {
    client: Client,
}

#[wasm_bindgen]
impl BuccanetClient {
    /// Creates a device on the relay; its keys stay in this page.
    pub async fn register(
        relay_url: String,
        name: String,
        device_kind: String,
        on_event: Function,
        on_state: Function,
    ) -> JsResult<BuccanetClient> {
        let host = Arc::new(JsHost { on_event, on_state });
        let client = Client::register(&relay_url, &name, kind(&device_kind)?, host).await.map_err(sdk_error)?;
        Ok(BuccanetClient { client })
    }

    pub fn restore(state: Uint8Array, on_event: Function, on_state: Function) -> JsResult<BuccanetClient> {
        let host = Arc::new(JsHost { on_event, on_state });
        let client = Client::restore(&state.to_vec(), host).map_err(sdk_error)?;
        Ok(BuccanetClient { client })
    }

    #[wasm_bindgen(js_name = deviceId)]
    pub fn device_id(&self) -> String {
        self.client.device_id()
    }

    pub fn name(&self) -> String {
        self.client.name()
    }

    /// Follows the inbox forever; call once and do not await.
    pub async fn run(&self) {
        self.client.run().await;
    }

    pub async fn sync(&self) -> JsResult<()> {
        self.client.sync().await.map_err(sdk_error)
    }

    pub async fn rooms(&self) -> JsResult<JsValue> {
        to_js(&self.client.rooms().await)
    }

    pub async fn messages(&self, room_id: String, after_seq: f64) -> JsResult<JsValue> {
        to_js(&self.client.messages(&room_id, after_seq as u64).await.map_err(sdk_error)?)
    }

    #[wasm_bindgen(js_name = createRoom)]
    pub async fn create_room(&self, title: Option<String>, approval: bool, max_members: u32) -> JsResult<JsValue> {
        let policy = RoomPolicy { approval, max_members, ..RoomPolicy::default() };
        to_js(&self.client.create_room(title, policy).await.map_err(sdk_error)?)
    }

    #[wasm_bindgen(js_name = createInvite)]
    pub async fn create_invite(&self, room_id: String) -> JsResult<String> {
        self.client.create_invite(&room_id).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = previewInvite)]
    pub async fn preview_invite(&self, link: String) -> JsResult<JsValue> {
        to_js(&self.client.preview_invite(&link).await.map_err(sdk_error)?)
    }

    /// What the relay shows of the room listed under `slug`.
    pub async fn listing(&self, slug: String) -> JsResult<JsValue> {
        to_js(&self.client.listing(&slug).await.map_err(sdk_error)?)
    }

    /// Asks to join the room listed under `slug`; the room arrives once an admin lets the device in.
    #[wasm_bindgen(js_name = joinListing)]
    pub async fn join_listing(&self, slug: String) -> JsResult<JsValue> {
        to_js(&self.client.join_listing(&slug).await.map_err(sdk_error)?)
    }

    /// The join requests this device sent that still wait for an admin.
    #[wasm_bindgen(js_name = waitingJoins)]
    pub async fn waiting_joins(&self) -> JsResult<JsValue> {
        to_js(&self.client.waiting_joins().await)
    }

    pub async fn join(&self, link: String) -> JsResult<JsValue> {
        to_js(&self.client.join(&link).await.map_err(sdk_error)?)
    }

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

    /// Away while the page is hidden; the rooms hear it with their next heartbeat.
    #[wasm_bindgen(js_name = setAway)]
    pub fn set_away(&self, away: bool) {
        self.client.set_away(away);
    }

    /// What the members of a room do now: presence, typing and read position.
    pub fn activity(&self, room_id: String) -> JsResult<JsValue> {
        to_js(&self.client.activity(&room_id))
    }

    /// The persons the person here chose as contacts, without the persons blocked.
    pub async fn contacts(&self) -> JsResult<JsValue> {
        to_js(&self.client.contacts().await)
    }

    /// The persons blocked, each with `blocked` set.
    pub async fn blocked(&self) -> JsResult<JsValue> {
        to_js(&self.client.blocked().await)
    }

    /// Adds a person met in a room, by the person id its members show.
    #[wasm_bindgen(js_name = addContact)]
    pub async fn add_contact(&self, person_id: String) -> JsResult<JsValue> {
        to_js(&self.client.add_contact(&person_id).await.map_err(sdk_error)?)
    }

    /// Adds the person of a contact link, once its card checks out.
    #[wasm_bindgen(js_name = addContactLink)]
    pub async fn add_contact_link(&self, link: String) -> JsResult<JsValue> {
        to_js(&self.client.add_contact_link(&link).await.map_err(sdk_error)?)
    }

    #[wasm_bindgen(js_name = removeContact)]
    pub async fn remove_contact(&self, person_id: String) -> JsResult<JsValue> {
        to_js(&self.client.remove_contact(&person_id).await.map_err(sdk_error)?)
    }

    pub async fn block(&self, person_id: String) -> JsResult<JsValue> {
        to_js(&self.client.block(&person_id).await.map_err(sdk_error)?)
    }

    /// Lifts a block on every device of the person; a person that was a contact is one again.
    pub async fn unblock(&self, person_id: String) -> JsResult<JsValue> {
        to_js(&self.client.unblock(&person_id).await.map_err(sdk_error)?)
    }

    /// The link that adds this person as a contact.
    #[wasm_bindgen(js_name = contactLink)]
    pub async fn contact_link(&self) -> JsResult<String> {
        self.client.contact_link().await.map_err(sdk_error)
    }

    /// Leaves this person's card on the relay under a fresh friend name: `{ name, expiresAt }`.
    #[wasm_bindgen(js_name = createHandle)]
    pub async fn create_handle(&self) -> JsResult<JsValue> {
        to_js(&self.client.create_handle().await.map_err(sdk_error)?)
    }

    /// Takes the card left under a friend name such as `@funnyMonkey` and adds its person as a contact.
    #[wasm_bindgen(js_name = claimHandle)]
    pub async fn claim_handle(&self, name: String) -> JsResult<JsValue> {
        to_js(&self.client.claim_handle(&name).await.map_err(sdk_error)?)
    }

    /// The direct chat with a person, opened now when there is none.
    #[wasm_bindgen(js_name = openDirect)]
    pub async fn open_direct(&self, person_id: String) -> JsResult<JsValue> {
        to_js(&self.client.open_direct(&person_id).await.map_err(sdk_error)?)
    }

    /// Invites contacts into a room through their mailboxes.
    #[wasm_bindgen(js_name = inviteContacts)]
    pub async fn invite_contacts(&self, room_id: String, persons: Vec<String>) -> JsResult<()> {
        self.client.invite_contacts(&room_id, &persons).await.map_err(sdk_error)
    }

    pub async fn invitations(&self) -> JsResult<JsValue> {
        to_js(&self.client.invitations().await)
    }

    #[wasm_bindgen(js_name = acceptInvitation)]
    pub async fn accept_invitation(&self, letter_id: String) -> JsResult<()> {
        self.client.accept_invitation(&letter_id).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = declineInvitation)]
    pub async fn decline_invitation(&self, letter_id: String) -> JsResult<()> {
        self.client.decline_invitation(&letter_id).await.map_err(sdk_error)
    }

    /// A link that adds a new device to this person.
    #[wasm_bindgen(js_name = linkDevice)]
    pub async fn link_device(&self) -> JsResult<String> {
        self.client.link_device().await.map_err(sdk_error)
    }

    /// Asks to join a person's devices from a link; returns the code the other device shows.
    #[wasm_bindgen(js_name = joinAsDevice)]
    pub async fn join_as_device(&self, link: String) -> JsResult<String> {
        self.client.join_as_device(&link).await.map_err(sdk_error)
    }

    pub async fn devices(&self) -> JsResult<JsValue> {
        to_js(&self.client.devices().await)
    }

    #[wasm_bindgen(js_name = unlinkDevice)]
    pub async fn unlink_device(&self, device_id: String) -> JsResult<()> {
        self.client.unlink_device(&device_id).await.map_err(sdk_error)
    }

    /// Deletes this device and what the relay holds under it. Once it resolves, delete the state
    /// kept from `onState`.
    #[wasm_bindgen(js_name = deleteThisDevice)]
    pub async fn delete_this_device(&self) -> JsResult<()> {
        self.client.delete_this_device().await.map_err(sdk_error)
    }

    /// Reports a person: `{ roomId?, subject, reason, details?, messageSeqs }`, `reason` one of
    /// `spam`, `harassment`, `sexualContent`, `violence`, `illegalContent`, `other`. Returns the report id.
    pub async fn report(&self, report: JsValue) -> JsResult<String> {
        self.client.report(from_js(report)?).await.map_err(sdk_error)
    }

    /// Sets this device's photo, a JPEG, PNG or WebP image of 64 KB at most, in every room and on
    /// the person's other devices. Returns the photo id.
    #[wasm_bindgen(js_name = setPhoto)]
    pub async fn set_photo(&self, bytes: Uint8Array) -> JsResult<String> {
        self.client.set_photo(bytes.to_vec()).await.map_err(sdk_error)
    }

    #[wasm_bindgen(js_name = removePhoto)]
    pub async fn remove_photo(&self) -> JsResult<()> {
        self.client.remove_photo().await.map_err(sdk_error)
    }

    /// The id of this device's photo, or undefined.
    #[wasm_bindgen(js_name = ownPhoto)]
    pub async fn own_photo(&self) -> Option<String> {
        self.client.own_photo().await
    }

    /// The image of a photo id that a member, a contact or this device shows, or undefined.
    pub async fn photo(&self, id: String) -> Option<Uint8Array> {
        self.client.photo(&id).await.map(|bytes| Uint8Array::from(bytes.as_slice()))
    }

    /// What this device shares: `{ shareTyping, shareRead, presence, photo }`, where `presence`
    /// and `photo` are `"everyone"`, `"contacts"` or `"nobody"`.
    pub async fn privacy(&self) -> JsResult<JsValue> {
        to_js(&self.client.privacy().await)
    }

    /// Changes what this device shares, in the shape `privacy()` returns. The photo and presence
    /// audiences reach the person's other devices. An object with the former `sharePresence`
    /// still reads, as `"everyone"` or `"nobody"`.
    #[wasm_bindgen(js_name = setPrivacy)]
    pub async fn set_privacy(&self, privacy: JsValue) -> JsResult<()> {
        self.client.set_privacy(from_js(privacy)?).await;
        Ok(())
    }
}
