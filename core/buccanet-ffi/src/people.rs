//! Records of people as foreign languages see them: friend names, reports, this person's
//! devices, contacts, invitations and what this device shares.

use buccanet_sdk as sdk;

use crate::types::DeviceKind;
use crate::{BuccanetClient, BuccanetError};

/// A friend name this person left on the relay, such as `@funnyMonkey`, for its first claim.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Handle {
    pub name: String,
    /// When the relay deletes it unclaimed, RFC 3339.
    pub expires_at: String,
}

impl From<sdk::Handle> for Handle {
    fn from(h: sdk::Handle) -> Self {
        Self { name: h.name, expires_at: h.expires_at }
    }
}

/// Why a person is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ReportReason {
    Spam,
    Harassment,
    SexualContent,
    Violence,
    IllegalContent,
    Other,
}

impl From<ReportReason> for sdk::ReportReason {
    fn from(reason: ReportReason) -> Self {
        match reason {
            ReportReason::Spam => sdk::ReportReason::Spam,
            ReportReason::Harassment => sdk::ReportReason::Harassment,
            ReportReason::SexualContent => sdk::ReportReason::SexualContent,
            ReportReason::Violence => sdk::ReportReason::Violence,
            ReportReason::IllegalContent => sdk::ReportReason::IllegalContent,
            ReportReason::Other => sdk::ReportReason::Other,
        }
    }
}

/// A report of a person: `subject` is a person id, or the device id of a member of `room_id`;
/// `message_seqs` are the seqs of the messages of `room_id` to quote.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Report {
    pub room_id: Option<String>,
    pub subject: String,
    pub reason: ReportReason,
    pub details: Option<String>,
    pub message_seqs: Vec<u64>,
}

impl From<Report> for sdk::Report {
    fn from(r: Report) -> Self {
        Self { room_id: r.room_id, subject: r.subject, reason: r.reason.into(), details: r.details, message_seqs: r.message_seqs }
    }
}

/// A device of this person.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DeviceInfo {
    pub device_id: String,
    pub name: String,
    pub this_device: bool,
}

impl From<sdk::DeviceInfo> for DeviceInfo {
    fn from(d: sdk::DeviceInfo) -> Self {
        Self { device_id: d.device_id, name: d.name, this_device: d.this_device }
    }
}

/// A person chosen as a contact.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Contact {
    pub person_id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub devices: Vec<String>,
    pub blocked: bool,
    /// The photo id of the first of the person's devices that has one.
    pub photo: Option<String>,
    /// The person has a mailbox, so it can be invited into a room.
    pub invitable: bool,
}

impl From<sdk::Contact> for Contact {
    fn from(c: sdk::Contact) -> Self {
        Self {
            person_id: c.person_id,
            name: c.name,
            kind: c.kind.into(),
            devices: c.devices,
            blocked: c.blocked,
            photo: c.photo,
            invitable: c.invitable,
        }
    }
}

/// An invitation from a person who is not a contact, waiting for an answer.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Invitation {
    pub letter_id: String,
    pub person_id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub room_id: String,
    pub direct: bool,
    pub title: Option<String>,
}

impl From<sdk::Invitation> for Invitation {
    fn from(i: sdk::Invitation) -> Self {
        Self {
            letter_id: i.letter_id,
            person_id: i.person_id,
            name: i.name,
            kind: i.kind.into(),
            room_id: i.room_id,
            direct: i.direct,
            title: i.title,
        }
    }
}

/// Who receives the person's photo or presence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Audience {
    Everyone,
    /// The rooms whose members are all contacts of the person or its own devices.
    Contacts,
    /// Only the person's own devices.
    Nobody,
}

impl From<sdk::Audience> for Audience {
    fn from(a: sdk::Audience) -> Self {
        match a {
            sdk::Audience::Everyone => Self::Everyone,
            sdk::Audience::Contacts => Self::Contacts,
            sdk::Audience::Nobody => Self::Nobody,
        }
    }
}

impl From<Audience> for sdk::Audience {
    fn from(a: Audience) -> Self {
        match a {
            Audience::Everyone => Self::Everyone,
            Audience::Contacts => Self::Contacts,
            Audience::Nobody => Self::Nobody,
        }
    }
}

/// What this device shares. Typing and read positions are on or off; the photo and presence go
/// to an audience the person's devices share. Typing, read positions and presence are
/// reciprocal: with presence for nobody, the device shows nobody else's.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct Privacy {
    pub share_typing: bool,
    pub share_read: bool,
    pub presence: Audience,
    pub photo: Audience,
}

impl From<sdk::Privacy> for Privacy {
    fn from(p: sdk::Privacy) -> Self {
        Self { share_typing: p.share_typing, share_read: p.share_read, presence: p.presence.into(), photo: p.photo.into() }
    }
}

impl From<Privacy> for sdk::Privacy {
    fn from(p: Privacy) -> Self {
        Self { share_typing: p.share_typing, share_read: p.share_read, presence: p.presence.into(), photo: p.photo.into() }
    }
}

/// A person shared in a room as a contact card.
#[derive(Debug, Clone, uniffi::Record)]
pub struct SharedContact {
    pub person_id: String,
    pub name: String,
    pub kind: DeviceKind,
}

impl From<sdk::SharedContact> for SharedContact {
    fn from(c: sdk::SharedContact) -> Self {
        Self { person_id: c.person_id, name: c.name, kind: c.kind.into() }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl BuccanetClient {
    /// Shares a person in a room as a contact card, which members may add.
    pub async fn queue_contact(&self, room_id: String, person_id: String) -> Result<crate::messages::ChatMessage, BuccanetError> {
        Ok(self.client.queue_contact(&room_id, &person_id).await?.into())
    }

    /// Adds the person a message shared as a contact card.
    pub async fn add_shared_contact(&self, room_id: String, message_id: String) -> Result<Vec<Contact>, BuccanetError> {
        Ok(self.client.add_shared_contact(&room_id, &message_id).await?.into_iter().map(Into::into).collect())
    }
}
