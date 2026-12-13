//! The Buccanet SDK for Swift, Kotlin and C#. Same Rust core as the CLI and the web app.

mod changes;
mod gatherings;
mod media;
mod messages;
mod notifications;
mod organizing;
mod people;
mod types;

use std::sync::Arc;

use buccanet_sdk as sdk;
use messages::*;
pub use notifications::{NotificationLevel, Platform};
use people::*;
use types::*;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum BuccanetError {
    /// `code` is a stable code for the app to word: the relay's code when it refused, such as
    /// `device_unknown`, which tells the app that the relay forgot this device; `network` when the
    /// relay could not be reached; `relay_unavailable` when something in front of it answered.
    #[error("{reason}")]
    Failed { reason: String, code: Option<String> },
}

impl From<sdk::SdkError> for BuccanetError {
    fn from(error: sdk::SdkError) -> Self {
        BuccanetError::Failed { reason: error.to_string(), code: error.code().map(str::to_string) }
    }
}

/// A room as a person sees it from an invite link, before joining.
#[derive(Debug, Clone, uniffi::Record)]
pub struct RoomPreview {
    pub room_id: String,
    pub title: Option<String>,
    pub member_count: u32,
    pub approval: bool,
    pub expires_at: String,
    /// This device is in the room already: offer to open it instead of joining.
    pub joined: bool,
}

/// Implemented by the app: receives events and persists the device state (Keychain, Keystore, DPAPI…).
#[uniffi::export(with_foreign)]
pub trait BuccanetHost: Send + Sync {
    fn on_event(&self, event: ClientEvent);
    fn save_state(&self, state: Vec<u8>);
}

struct HostBridge(Arc<dyn BuccanetHost>);

impl sdk::ClientHost for HostBridge {
    fn on_event(&self, event: sdk::ClientEvent) {
        self.0.on_event(event.into());
    }

    fn save_state(&self, state: Vec<u8>) {
        self.0.save_state(state);
    }
}

#[derive(uniffi::Object)]
pub struct BuccanetClient {
    client: sdk::Client,
}

#[uniffi::export(async_runtime = "tokio")]
impl BuccanetClient {
    /// Creates a device on the relay; its keys are generated here and never leave the app.
    #[uniffi::constructor]
    pub async fn register(
        relay_url: String,
        name: String,
        kind: DeviceKind,
        host: Arc<dyn BuccanetHost>,
    ) -> Result<Arc<Self>, BuccanetError> {
        let client = sdk::Client::register(&relay_url, &name, kind.into(), Arc::new(HostBridge(host))).await?;
        Ok(Arc::new(Self { client }))
    }

    /// Reopens the device from the last blob given to `save_state`.
    #[uniffi::constructor]
    pub fn restore(state: Vec<u8>, host: Arc<dyn BuccanetHost>) -> Result<Arc<Self>, BuccanetError> {
        let client = sdk::Client::restore(&state, Arc::new(HostBridge(host)))?;
        Ok(Arc::new(Self { client }))
    }

    pub fn device_id(&self) -> String {
        self.client.device_id()
    }

    pub fn name(&self) -> String {
        self.client.name()
    }

    /// Follows the inbox until the task is cancelled.
    pub async fn run(&self) {
        self.client.run().await;
    }

    pub async fn sync(&self) -> Result<(), BuccanetError> {
        Ok(self.client.sync().await?)
    }

    pub async fn rooms(&self) -> Vec<RoomInfo> {
        self.client.rooms().await.into_iter().map(Into::into).collect()
    }

    pub async fn messages(&self, room_id: String, after_seq: u64) -> Result<Vec<ChatMessage>, BuccanetError> {
        Ok(self.client.messages(&room_id, after_seq).await?.into_iter().map(Into::into).collect())
    }

    /// Up to `limit` messages before `before_seq`, or the newest when it is none, oldest first.
    pub async fn messages_page(&self, room_id: String, before_seq: Option<u64>, limit: u32) -> Result<MessagePage, BuccanetError> {
        Ok(self.client.messages_page(&room_id, before_seq, limit).await?.into())
    }

    /// The message of `message_id` with up to `radius` messages on each side, to jump to it.
    pub async fn message_window(&self, room_id: String, message_id: String, radius: u32) -> Result<Option<MessagePage>, BuccanetError> {
        Ok(self.client.message_window(&room_id, &message_id, radius).await?.map(Into::into))
    }

    /// Keeps the room's draft as written and the id of the message it answers; a blank text clears
    /// the text and no id the reply. Call it at a measured pace, and when a reply is picked or dropped.
    pub async fn set_draft(&self, room_id: String, text: String, reply_to: Option<String>) -> Result<(), BuccanetError> {
        Ok(self.client.set_draft(&room_id, &text, reply_to.as_deref()).await?)
    }

    pub async fn create_room(&self, title: Option<String>, policy: RoomPolicy) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.create_room(title, policy.into()).await?.into())
    }

    pub async fn create_invite(&self, room_id: String) -> Result<String, BuccanetError> {
        Ok(self.client.create_invite(&room_id).await?)
    }

    /// What a person sees before joining from a link: the room's name, member count, whether an
    /// admin decides, and until when it works. An expired or revoked link fails with the code
    /// `invite_expired`.
    pub async fn preview_invite(&self, link: String) -> Result<RoomPreview, BuccanetError> {
        let p = self.client.preview_invite(&link).await?;
        Ok(RoomPreview {
            room_id: p.room_id,
            title: p.title,
            member_count: p.member_count,
            approval: p.approval,
            expires_at: p.expires_at,
            joined: p.joined,
        })
    }

    pub async fn join(&self, link: String) -> Result<JoinPending, BuccanetError> {
        let pending = self.client.join(&link).await?;
        Ok(JoinPending { room_id: pending.room_id, request_id: pending.request_id })
    }

    pub async fn pending_requests(&self, room_id: String) -> Result<Vec<PendingJoin>, BuccanetError> {
        Ok(self.client.pending_requests(&room_id).await?.into_iter().map(Into::into).collect())
    }

    pub async fn approve(&self, room_id: String, request_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.approve(&room_id, &request_id).await?)
    }

    pub async fn reject(&self, room_id: String, request_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.reject(&room_id, &request_id).await?)
    }

    pub async fn rename_room(&self, room_id: String, title: String) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.rename_room(&room_id, &title).await?.into())
    }

    pub async fn set_room_rules(&self, room_id: String, text: String) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.set_room_rules(&room_id, &text).await?.into())
    }

    pub async fn leave_room(&self, room_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.leave_room(&room_id).await?)
    }

    pub async fn set_admin(&self, room_id: String, device_id: String, admin: bool) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.set_admin(&room_id, &device_id, admin).await?.into())
    }

    pub async fn remove_member(&self, room_id: String, device_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.remove_member(&room_id, &device_id).await?)
    }

    pub async fn send_text(&self, room_id: String, text: String) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.send_text(&room_id, &text).await?.into())
    }

    /// Puts a text in the outbox and returns it at once as pending; `Outgoing` events follow it.
    pub async fn queue_text(&self, room_id: String, text: String) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.queue_text(&room_id, &text).await?.into())
    }

    /// The pending and failed messages of a room, in the order they were written.
    pub async fn outbox(&self, room_id: String) -> Result<Vec<ChatMessage>, BuccanetError> {
        Ok(self.client.outbox(&room_id).await?.into_iter().map(Into::into).collect())
    }

    /// Sends a failed or postponed message again, now.
    pub async fn retry_message(&self, room_id: String, message_id: String) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.retry_message(&room_id, &message_id).await?.into())
    }

    /// Takes a message out of the outbox without sending it.
    pub async fn discard_message(&self, room_id: String, message_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.discard_message(&room_id, &message_id).await?)
    }

    /// Records that the person read a room up to `seq`.
    pub async fn mark_read(&self, room_id: String, seq: u64) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.mark_read(&room_id, seq).await?.into())
    }

    /// Call on each change of the draft: true while the person types, false once sent or cleared.
    pub async fn set_typing(&self, room_id: String, active: bool) -> Result<(), BuccanetError> {
        Ok(self.client.set_typing(&room_id, active).await?)
    }

    /// Tells a room that the person records a voice message, or stopped.
    pub async fn set_recording(&self, room_id: String, active: bool) -> Result<(), BuccanetError> {
        Ok(self.client.set_recording(&room_id, active).await?)
    }

    /// Away while the app is in the background.
    pub fn set_away(&self, away: bool) {
        self.client.set_away(away);
    }

    /// What the members of a room do now.
    pub fn activity(&self, room_id: String) -> Vec<Activity> {
        self.client.activity(&room_id).into_iter().map(Into::into).collect()
    }

    /// The persons chosen as contacts. It leaves out the persons blocked, which `blocked` lists.
    pub async fn contacts(&self) -> Vec<Contact> {
        self.client.contacts().await.into_iter().map(Into::into).collect()
    }

    /// The persons blocked, each with `blocked` set.
    pub async fn blocked(&self) -> Vec<Contact> {
        self.client.blocked().await.into_iter().map(Into::into).collect()
    }

    /// Adds a person met in a room, by the person id its members show.
    pub async fn add_contact(&self, person_id: String) -> Result<Vec<Contact>, BuccanetError> {
        Ok(self.client.add_contact(&person_id).await?.into_iter().map(Into::into).collect())
    }

    /// Adds the person of a contact link, once its card checks out.
    pub async fn add_contact_link(&self, link: String) -> Result<Vec<Contact>, BuccanetError> {
        Ok(self.client.add_contact_link(&link).await?.into_iter().map(Into::into).collect())
    }

    pub async fn remove_contact(&self, person_id: String) -> Result<Vec<Contact>, BuccanetError> {
        Ok(self.client.remove_contact(&person_id).await?.into_iter().map(Into::into).collect())
    }

    pub async fn block(&self, person_id: String) -> Result<Vec<Contact>, BuccanetError> {
        Ok(self.client.block(&person_id).await?.into_iter().map(Into::into).collect())
    }

    /// Lifts a block on every device of the person; a person that was a contact is one again.
    pub async fn unblock(&self, person_id: String) -> Result<Vec<Contact>, BuccanetError> {
        Ok(self.client.unblock(&person_id).await?.into_iter().map(Into::into).collect())
    }

    /// The link that adds this person as a contact.
    pub async fn contact_link(&self) -> Result<String, BuccanetError> {
        Ok(self.client.contact_link().await?)
    }

    /// Leaves this person's card on the relay under a fresh friend name, for its first claim within ten minutes.
    pub async fn create_handle(&self) -> Result<Handle, BuccanetError> {
        Ok(self.client.create_handle().await?.into())
    }

    /// Takes the card left under a friend name such as `@funnyMonkey` and adds its person as a contact.
    pub async fn claim_handle(&self, name: String) -> Result<Vec<Contact>, BuccanetError> {
        Ok(self.client.claim_handle(&name).await?.into_iter().map(Into::into).collect())
    }

    /// The direct chat with a person, opened now when there is none.
    pub async fn open_direct(&self, person_id: String) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.open_direct(&person_id).await?.into())
    }

    /// Invites contacts into a room through their mailboxes.
    pub async fn invite_contacts(&self, room_id: String, persons: Vec<String>) -> Result<(), BuccanetError> {
        Ok(self.client.invite_contacts(&room_id, &persons).await?)
    }

    pub async fn invitations(&self) -> Vec<Invitation> {
        self.client.invitations().await.into_iter().map(Into::into).collect()
    }

    pub async fn accept_invitation(&self, letter_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.accept_invitation(&letter_id).await?)
    }

    pub async fn decline_invitation(&self, letter_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.decline_invitation(&letter_id).await?)
    }

    /// A link that adds a new device to this person.
    pub async fn link_device(&self) -> Result<String, BuccanetError> {
        Ok(self.client.link_device().await?)
    }

    /// Asks to join a person's devices from a link; returns the code the other device shows.
    pub async fn join_as_device(&self, link: String) -> Result<String, BuccanetError> {
        Ok(self.client.join_as_device(&link).await?)
    }

    pub async fn devices(&self) -> Vec<DeviceInfo> {
        self.client.devices().await.into_iter().map(Into::into).collect()
    }

    pub async fn unlink_device(&self, device_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.unlink_device(&device_id).await?)
    }

    /// Deletes this device: it leaves every room, leaves its person, or deletes the person's
    /// mailbox when it is the last device, and the relay deletes what it holds under it. Once it
    /// returns, delete the state blob kept from `save_state` and stop `run`.
    pub async fn delete_this_device(&self) -> Result<(), BuccanetError> {
        Ok(self.client.delete_this_device().await?)
    }

    /// Reports a person to the relay's operator, with the messages chosen; returns the report id.
    /// Call `block` after it to block the person as well.
    pub async fn report(&self, report: Report) -> Result<String, BuccanetError> {
        Ok(self.client.report(report.into()).await?)
    }

    /// Sets this device's photo, a JPEG, PNG or WebP image of 64 KB at most, in every room and on
    /// the person's other devices. Returns the photo id.
    pub async fn set_photo(&self, bytes: Vec<u8>) -> Result<String, BuccanetError> {
        Ok(self.client.set_photo(bytes).await?)
    }

    pub async fn remove_photo(&self) -> Result<(), BuccanetError> {
        Ok(self.client.remove_photo().await?)
    }

    /// The id of this device's photo.
    pub async fn own_photo(&self) -> Option<String> {
        self.client.own_photo().await
    }

    /// The image of a photo id that a member, a contact or this device shows.
    pub async fn photo(&self, id: String) -> Option<Vec<u8>> {
        self.client.photo(&id).await
    }

    pub async fn privacy(&self) -> Privacy {
        self.client.privacy().await.into()
    }

    /// Changes what this device shares. The photo and presence audiences reach the person's
    /// other devices, and a narrower photo audience removes the photo where it no longer goes.
    pub async fn set_privacy(&self, privacy: Privacy) {
        self.client.set_privacy(privacy.into()).await;
    }

    /// Hands over the push token from Firebase or Apple, on start and whenever it changes, so the
    /// relay can wake this device while its app is closed.
    pub async fn set_push_token(&self, platform: Platform, token: String) -> Result<(), BuccanetError> {
        Ok(self.client.set_push_token(platform.into(), token).await?)
    }

    /// Stops the relay waking this device, as when the person turns notifications off.
    pub async fn clear_push_token(&self) -> Result<(), BuccanetError> {
        Ok(self.client.clear_push_token().await?)
    }

    pub async fn set_room_notifications(&self, room_id: String, level: NotificationLevel) -> Result<(), BuccanetError> {
        Ok(self.client.set_room_notifications(&room_id, level.into()).await?)
    }

    /// Silences a member of a room, named by its device, or hears it again.
    pub async fn set_member_silenced(&self, room_id: String, device_id: String, silenced: bool) -> Result<(), BuccanetError> {
        Ok(self.client.set_member_silenced(&room_id, &device_id, silenced).await?)
    }

    /// Whether a message calls for a notification now; ask before showing each one.
    pub async fn notifies(&self, message: ChatMessage) -> bool {
        self.client.notifies(&message.into()).await
    }
}

/// The default policy for new rooms.
#[uniffi::export]
pub fn default_room_policy() -> RoomPolicy {
    sdk::RoomPolicy::default().into()
}

/// The text to share for a room invite: the link, and the command AI agents run.
#[uniffi::export]
pub fn invite_message(link: String) -> String {
    sdk::invite_message(&link)
}

/// The terminal command an AI agent runs to join from an invite link.
#[uniffi::export]
pub fn agent_join_command(link: String) -> String {
    sdk::agent_join_command(&link)
}
