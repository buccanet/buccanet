//! Polls, events, what happened in a room, and its settings, as foreign languages see them, with
//! the calls that ask, answer and change them, and safety numbers.

use buccanet_sdk as sdk;

use crate::messages::ChatMessage;
use crate::types::RoomInfo;
use crate::{BuccanetClient, BuccanetError};

#[derive(Debug, Clone, uniffi::Record)]
pub struct PollOption {
    pub text: String,
    pub votes: u32,
    pub mine: bool,
    pub voters: Vec<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PollView {
    pub question: String,
    pub options: Vec<PollOption>,
    pub multiple: bool,
    pub closed: bool,
    pub voters: u32,
    /// When answers stop, in milliseconds since the epoch, for a poll with a deadline.
    pub closes_at_ms: Option<u64>,
}

/// An event: times are RFC 3339 instants, shown in the person's time zone.
#[derive(Debug, Clone, uniffi::Record)]
pub struct EventInfo {
    pub title: String,
    pub starts_at: String,
    pub ends_at: Option<String>,
    pub location: Option<String>,
    pub description: Option<String>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RsvpAnswer {
    Going,
    Maybe,
    Declined,
    None,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EventView {
    pub info: EventInfo,
    pub going: Vec<String>,
    pub maybe: Vec<String>,
    pub declined: Vec<String>,
    pub mine: RsvpAnswer,
}

/// What happened to a room, shown among its messages.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum SystemEvent {
    MemberJoined { device_id: String, name: String },
    MemberLeft { device_id: String, name: String },
    AdminAdded { device_id: String, name: String },
    AdminRemoved { device_id: String, name: String },
    TitleChanged { title: String },
    DescriptionChanged,
    PhotoChanged,
    AdminsOnly { on: bool },
    Disappearing { secs: u32 },
    HistorySharing { on: bool },
}

/// What the person chose for a new group, step by step.
#[derive(Debug, Clone, uniffi::Record)]
pub struct GroupDraft {
    pub title: String,
    pub description: Option<String>,
    /// A JPEG, PNG or WebP of 64 KB at most; empty for none.
    pub photo: Vec<u8>,
    pub policy: crate::types::RoomPolicy,
    pub settings: SettingsEdit,
    /// The persons invited, by person id.
    pub persons: Vec<String>,
}

impl From<GroupDraft> for sdk::GroupDraft {
    fn from(d: GroupDraft) -> Self {
        let settings = sdk::SettingsEdit {
            listed: None,
            admins_only: d.settings.admins_only,
            disappearing_secs: d.settings.disappearing_secs,
            share_history: d.settings.share_history,
        };
        Self { title: d.title, description: d.description, photo: d.photo, policy: d.policy.into(), settings, persons: d.persons }
    }
}

/// What a room's details gather: photos and videos, files, voice messages, links or polls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SharedKind {
    Media,
    Files,
    Voice,
    Links,
    Polls,
}

impl From<SharedKind> for sdk::SharedKind {
    fn from(kind: SharedKind) -> Self {
        match kind {
            SharedKind::Media => sdk::SharedKind::Media,
            SharedKind::Files => sdk::SharedKind::Files,
            SharedKind::Voice => sdk::SharedKind::Voice,
            SharedKind::Links => sdk::SharedKind::Links,
            SharedKind::Polls => sdk::SharedKind::Polls,
        }
    }
}

/// What an admin changes of a room's settings; none leaves a setting as it is.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct SettingsEdit {
    pub admins_only: Option<bool>,
    pub disappearing_secs: Option<u32>,
    pub share_history: Option<bool>,
}

impl From<sdk::EventInfo> for EventInfo {
    fn from(e: sdk::EventInfo) -> Self {
        Self {
            title: e.title,
            starts_at: e.starts_at,
            ends_at: e.ends_at,
            location: e.location,
            description: e.description,
            cancelled: e.cancelled,
        }
    }
}

impl From<EventInfo> for sdk::EventInfo {
    fn from(e: EventInfo) -> Self {
        Self {
            title: e.title,
            starts_at: e.starts_at,
            ends_at: e.ends_at,
            location: e.location,
            description: e.description,
            cancelled: e.cancelled,
        }
    }
}

impl From<sdk::RsvpAnswer> for RsvpAnswer {
    fn from(a: sdk::RsvpAnswer) -> Self {
        match a {
            sdk::RsvpAnswer::Going => RsvpAnswer::Going,
            sdk::RsvpAnswer::Maybe => RsvpAnswer::Maybe,
            sdk::RsvpAnswer::Declined => RsvpAnswer::Declined,
            sdk::RsvpAnswer::None => RsvpAnswer::None,
        }
    }
}

impl From<RsvpAnswer> for sdk::RsvpAnswer {
    fn from(a: RsvpAnswer) -> Self {
        match a {
            RsvpAnswer::Going => sdk::RsvpAnswer::Going,
            RsvpAnswer::Maybe => sdk::RsvpAnswer::Maybe,
            RsvpAnswer::Declined => sdk::RsvpAnswer::Declined,
            RsvpAnswer::None => sdk::RsvpAnswer::None,
        }
    }
}

impl From<sdk::PollView> for PollView {
    fn from(p: sdk::PollView) -> Self {
        let options = p.options.into_iter().map(|o| PollOption { text: o.text, votes: o.votes, mine: o.mine, voters: o.voters }).collect();
        Self { question: p.question, options, multiple: p.multiple, closed: p.closed, voters: p.voters, closes_at_ms: p.closes_at_ms }
    }
}

impl From<PollView> for sdk::PollView {
    fn from(p: PollView) -> Self {
        let options =
            p.options.into_iter().map(|o| sdk::PollOption { text: o.text, votes: o.votes, mine: o.mine, voters: o.voters }).collect();
        Self { question: p.question, options, multiple: p.multiple, closed: p.closed, voters: p.voters, closes_at_ms: p.closes_at_ms }
    }
}

impl From<sdk::EventView> for EventView {
    fn from(e: sdk::EventView) -> Self {
        Self { info: e.info.into(), going: e.going, maybe: e.maybe, declined: e.declined, mine: e.mine.into() }
    }
}

impl From<EventView> for sdk::EventView {
    fn from(e: EventView) -> Self {
        Self { info: e.info.into(), going: e.going, maybe: e.maybe, declined: e.declined, mine: e.mine.into() }
    }
}

impl From<sdk::SystemEvent> for SystemEvent {
    fn from(e: sdk::SystemEvent) -> Self {
        use sdk::SystemEvent as S;
        match e {
            S::MemberJoined { device_id, name } => SystemEvent::MemberJoined { device_id, name },
            S::MemberLeft { device_id, name } => SystemEvent::MemberLeft { device_id, name },
            S::AdminAdded { device_id, name } => SystemEvent::AdminAdded { device_id, name },
            S::AdminRemoved { device_id, name } => SystemEvent::AdminRemoved { device_id, name },
            S::TitleChanged { title } => SystemEvent::TitleChanged { title },
            S::DescriptionChanged => SystemEvent::DescriptionChanged,
            S::PhotoChanged => SystemEvent::PhotoChanged,
            S::AdminsOnly { on } => SystemEvent::AdminsOnly { on },
            S::Disappearing { secs } => SystemEvent::Disappearing { secs },
            S::HistorySharing { on } => SystemEvent::HistorySharing { on },
        }
    }
}

impl From<SystemEvent> for sdk::SystemEvent {
    fn from(e: SystemEvent) -> Self {
        use sdk::SystemEvent as S;
        match e {
            SystemEvent::MemberJoined { device_id, name } => S::MemberJoined { device_id, name },
            SystemEvent::MemberLeft { device_id, name } => S::MemberLeft { device_id, name },
            SystemEvent::AdminAdded { device_id, name } => S::AdminAdded { device_id, name },
            SystemEvent::AdminRemoved { device_id, name } => S::AdminRemoved { device_id, name },
            SystemEvent::TitleChanged { title } => S::TitleChanged { title },
            SystemEvent::DescriptionChanged => S::DescriptionChanged,
            SystemEvent::PhotoChanged => S::PhotoChanged,
            SystemEvent::AdminsOnly { on } => S::AdminsOnly { on },
            SystemEvent::Disappearing { secs } => S::Disappearing { secs },
            SystemEvent::HistorySharing { on } => S::HistorySharing { on },
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl BuccanetClient {
    /// Asks a poll of 2 to 12 options.
    pub async fn queue_poll(
        &self,
        room_id: String,
        question: String,
        options: Vec<String>,
        multiple: bool,
    ) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.queue_poll(&room_id, &question, options, multiple).await?.into())
    }

    /// Asks a poll whose answers stop at `closes_at_ms`, in milliseconds since the epoch.
    pub async fn queue_poll_closing(
        &self,
        room_id: String,
        question: String,
        options: Vec<String>,
        multiple: bool,
        closes_at_ms: Option<u64>,
    ) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.queue_poll_closing(&room_id, &question, options, multiple, closes_at_ms).await?.into())
    }

    /// Gives a poll this person asked a new question, within the edit window; answers still count.
    pub async fn edit_poll(&self, room_id: String, message_id: String, question: String) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.edit_poll(&room_id, &message_id, &question).await?.into())
    }

    /// Proposes an event.
    pub async fn queue_event(&self, room_id: String, event: EventInfo) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.queue_event(&room_id, event.into()).await?.into())
    }

    /// Answers a poll with the indexes chosen; none takes the answer back.
    pub async fn vote(&self, room_id: String, message_id: String, choices: Vec<u32>) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.vote(&room_id, &message_id, choices).await?.into())
    }

    pub async fn close_poll(&self, room_id: String, message_id: String) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.close_poll(&room_id, &message_id).await?.into())
    }

    pub async fn rsvp(&self, room_id: String, message_id: String, answer: RsvpAnswer) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.rsvp(&room_id, &message_id, answer.into()).await?.into())
    }

    /// Changes or cancels an event this person proposed.
    pub async fn update_event(&self, room_id: String, message_id: String, event: EventInfo) -> Result<ChatMessage, BuccanetError> {
        Ok(self.client.update_event(&room_id, &message_id, event.into()).await?.into())
    }

    /// Creates a group with its name, description, photo and settings, and invites its persons.
    pub async fn create_group(&self, draft: GroupDraft) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.create_group(draft.into()).await?.into())
    }

    /// Changes a room's settings as its admin.
    pub async fn set_room_settings(&self, room_id: String, edit: SettingsEdit) -> Result<RoomInfo, BuccanetError> {
        let edit = sdk::SettingsEdit {
            listed: None,
            admins_only: edit.admins_only,
            disappearing_secs: edit.disappearing_secs,
            share_history: edit.share_history,
        };
        Ok(self.client.set_room_settings(&room_id, edit).await?.into())
    }

    pub async fn set_room_description(&self, room_id: String, description: String) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.set_room_description(&room_id, &description).await?.into())
    }

    /// Sets a room's photo, a JPEG, PNG or WebP of 64 KB at most; empty removes it.
    pub async fn set_room_photo(&self, room_id: String, bytes: Vec<u8>) -> Result<RoomInfo, BuccanetError> {
        Ok(self.client.set_room_photo(&room_id, bytes).await?.into())
    }

    pub async fn room_photo(&self, room_id: String) -> Result<Option<Vec<u8>>, BuccanetError> {
        Ok(self.client.room_photo(&room_id).await?)
    }

    /// The 60 digit safety number of this device and another member's.
    pub async fn safety_number(&self, device_id: String) -> Result<String, BuccanetError> {
        Ok(self.client.safety_number(&device_id).await?)
    }

    pub async fn set_verified(&self, device_id: String, verified: bool) -> Result<(), BuccanetError> {
        Ok(self.client.set_verified(&device_id, verified).await?)
    }

    /// The messages of a room that hold `kind`, newest first, for its details screen.
    pub async fn shared_in_room(&self, room_id: String, kind: SharedKind) -> Result<Vec<ChatMessage>, BuccanetError> {
        Ok(self.client.shared_in_room(&room_id, kind.into()).await?.into_iter().map(Into::into).collect())
    }

    pub async fn keep_archived(&self) -> bool {
        self.client.keep_archived().await
    }
}

/// An invite link this device made for a room.
#[derive(Debug, Clone, uniffi::Record)]
pub struct InviteLinkInfo {
    pub invite_id: String,
    pub link: String,
    pub expires_at: String,
}

#[uniffi::export(async_runtime = "tokio")]
impl BuccanetClient {
    /// The links this device made for a room that still work, newest first.
    pub async fn invite_links(&self, room_id: String) -> Result<Vec<InviteLinkInfo>, BuccanetError> {
        let links = self.client.invite_links(&room_id).await?;
        Ok(links.into_iter().map(|l| InviteLinkInfo { invite_id: l.invite_id, link: l.link, expires_at: l.expires_at }).collect())
    }

    /// Revokes a link of the room as its admin.
    pub async fn revoke_invite(&self, room_id: String, invite_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.revoke_invite(&room_id, &invite_id).await?)
    }
}
