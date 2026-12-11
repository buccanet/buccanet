//! The devices of one person, as WhatsApp and Signal link a phone and a computer. A device of the
//! person makes a link to its private devices room; the new device opens it, both screens show
//! the same short code, and the person lets the new device in. The first device then proposes the
//! roster link that adds it, the new device signs it, and the first hands over the person's
//! secrets, contacts and direct chats. Unlinking removes the device everywhere and renews the
//! person's mailbox and invite key, which the removed device knew.

use buccanet_protocol::api::RoomPolicy;
use buccanet_protocol::certificate::DeviceCertificate;
use buccanet_protocol::crypto::{self, sha256};
use buccanet_protocol::devices::{DevicesMessage, PersonSecrets, RoomInvite};
use buccanet_protocol::envelope::Envelope;
use buccanet_protocol::kind::RoomKind;
use buccanet_protocol::person::{PersonDevice, RosterChange, RosterLink, verify_chain};
use serde::{Deserialize, Serialize};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::persons::OwnMailbox;
use crate::state::KeyPair;

const CODE_LABEL: &[u8] = b"buccanet device code v1\0";

/// The code both screens show while a device is linked: from the new device's key and the room,
/// so a device that is not the one in the person's hand shows another code.
pub fn device_code(public_key: &[u8], room_id: &str) -> String {
    let digest = sha256(&[CODE_LABEL, room_id.as_bytes(), &[0], public_key].concat());
    let number = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{:03} {:03}", number / 1000, number % 1000)
}

/// A device of the person, as apps list them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub device_id: String,
    pub name: String,
    pub this_device: bool,
}

/// What a device is called before its signed profile reaches this one: its id's first characters.
fn unnamed_device(device_id: &str) -> String {
    format!("Device {}", device_id.chars().take(8).collect::<String>())
}

fn state_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::State(error.to_string())
}

impl Inner {
    /// This person's devices, each named by its signed profile.
    pub(crate) fn device_list(&self) -> Vec<DeviceInfo> {
        let me = &self.state.identity.device_id;
        let Some(roster) = self.state.person.as_ref().and_then(|person| verify_chain(&person.chain).ok()) else { return Vec::new() };
        roster
            .devices
            .into_iter()
            .map(|device| {
                let name = match self.state.profiles.get(&device.device_id) {
                    Some(profile) => profile.name.clone(),
                    None if &device.device_id == me => self.state.identity.name.clone(),
                    None => unnamed_device(&device.device_id),
                };
                DeviceInfo { this_device: &device.device_id == me, device_id: device.device_id, name }
            })
            .collect()
    }

    pub(crate) fn devices_room(&self) -> Option<String> {
        let devices = |room: &&crate::room_state::RoomState| matches!(room.kind, Some(RoomKind::Devices { .. }));
        self.state.rooms.values().find(devices).map(|room| room.room_id.clone())
    }

    /// The roster link that adds `device`, signed by this device.
    fn propose(&mut self, device: PersonDevice) -> Result<(Vec<RosterLink>, RosterLink), SdkError> {
        let person = self.state.person.as_ref().ok_or_else(|| SdkError::State("this device has no person yet".into()))?;
        let last = person.chain.last().ok_or_else(|| SdkError::State("the roster is empty".into()))?;
        let (version, prev, me) = (last.version + 1, last.hash(), self.state.identity.device_id.clone());
        let change = RosterChange::Add { device };
        let signature = self.mls.sign(&RosterLink::signed_bytes(version, &prev, &change, &me))?;
        let link = RosterLink { version, prev, change, signer: me, signature, added_signature: None };
        let chain = person.chain.clone();
        if let Some(person) = self.state.person.as_mut() {
            person.proposal = Some(link.clone());
        }
        Ok((chain, link))
    }

    /// Signs a proposed link that adds this device to a roster that checks out.
    fn sign_proposal(&self, chain: &[RosterLink], link: &RosterLink) -> Option<Vec<u8>> {
        let roster = verify_chain(chain).ok()?;
        let adds_me = matches!(&link.change, RosterChange::Add { device } if device.device_id == self.state.identity.device_id);
        let follows = Some(link.prev.clone()) == chain.last().map(RosterLink::hash) && roster.device(&link.signer).is_some();
        (adds_me && follows)
            .then(|| self.mls.sign(&RosterLink::signed_bytes(link.version, &link.prev, &link.change, &link.signer)).ok())
            .flatten()
    }

    /// Completes the proposed link with the new device's signature. Returns the device added.
    fn complete(&mut self, version: u64, signature: Vec<u8>) -> Option<String> {
        let person = self.state.person.as_mut()?;
        let mut link = person.proposal.take().filter(|link| link.version == version)?;
        let RosterChange::Add { device } = &link.change else { return None };
        let device_id = device.device_id.clone();
        link.added_signature = Some(signature);
        let mut chain = person.chain.clone();
        chain.push(link);
        verify_chain(&chain).ok()?;
        person.chain = chain;
        person.version += 1;
        Some(device_id)
    }

    /// What the person's devices share, with the relay's certificates of the devices its roster lists.
    pub(crate) fn secrets(&self) -> Option<PersonSecrets> {
        let person = self.state.person.as_ref()?;
        let roster = verify_chain(&person.chain).ok()?;
        let certificates = person.certificates.iter().cloned().chain(self.state.certificate.clone());
        Some(PersonSecrets {
            chain: person.chain.clone(),
            invite_private: person.invite.private.clone(),
            invite_public: person.invite.public.clone(),
            mailbox_id: person.mailbox.as_ref().map(|mailbox| mailbox.id.clone()),
            mailbox_secret: person.mailbox.as_ref().map(|mailbox| mailbox.secret.clone()),
            version: person.version,
            certificates: certificates.filter(|known| roster.device(&known.device_id).is_some()).collect(),
        })
    }

    /// Takes the person's secrets from another device of it, when the roster lists this device.
    fn adopt_secrets(&mut self, secrets: PersonSecrets) -> bool {
        let Ok(roster) = verify_chain(&secrets.chain) else { return false };
        if roster.device(&self.state.identity.device_id).is_none() {
            return false;
        }
        let held = self.state.person.as_ref();
        let same_person = held.and_then(|person| verify_chain(&person.chain).ok()).is_some_and(|own| own.person_id == roster.person_id);
        if same_person && held.is_some_and(|person| person.version >= secrets.version) {
            return false;
        }
        let mailbox = secrets.mailbox_id.zip(secrets.mailbox_secret).map(|(id, secret)| OwnMailbox { id, secret });
        let invite = KeyPair { private: secrets.invite_private, public: secrets.invite_public };
        let me = self.state.identity.device_id.clone();
        let certificates = secrets.certificates.into_iter().filter(|known| known.device_id != me).collect();
        self.state.person = Some(crate::persons::OwnPerson {
            chain: secrets.chain,
            invite,
            version: secrets.version,
            mailbox,
            proposal: None,
            certificates,
        });
        true
    }
}

impl Client {
    /// A link that adds a new device to this person: open it on the new device.
    pub async fn link_device(&self) -> Result<String, SdkError> {
        let existing = self.inner.lock().await.devices_room();
        let room_id = match existing {
            Some(room_id) => room_id,
            None => {
                let person =
                    self.inner.lock().await.own_person_id().ok_or_else(|| SdkError::State("this device has no person yet".into()))?;
                self.create_room_as(None, RoomPolicy::default(), Some(RoomKind::Devices { person })).await?.room_id
            }
        };
        Ok(self.create_invite(&room_id).await?.replacen("/join/", "/link/", 1))
    }

    /// Asks to join a person's devices from a link. Returns the code the other device shows.
    pub async fn join_as_device(&self, link: &str) -> Result<String, SdkError> {
        let pending = self.join(link).await?;
        Ok(device_code(&self.inner.lock().await.state.identity.public_key, &pending.room_id))
    }

    /// This person's devices.
    pub async fn devices(&self) -> Vec<DeviceInfo> {
        self.inner.lock().await.device_list()
    }

    /// Proposes the roster link of a device just let into the devices room.
    pub(crate) async fn propose_device(&self, room_id: &str, device: PersonDevice, certificate: DeviceCertificate) -> Result<(), SdkError> {
        let (chain, link) = {
            let mut inner = self.inner.lock().await;
            let proposed = inner.propose(device)?;
            if let Some(person) = inner.state.person.as_mut() {
                person.certificates.retain(|known| known.device_id != certificate.device_id);
                person.certificates.push(certificate);
            }
            self.persist(&inner);
            proposed
        };
        self.send_envelope(room_id, &Envelope::Devices(DevicesMessage::RosterProposal { chain, link })).await.map(|_| ())
    }

    /// Takes what another device of the person said in their devices room.
    pub(crate) async fn on_devices_message(&self, room_id: &str, sender: &str, message: DevicesMessage) -> Result<(), SdkError> {
        match message {
            DevicesMessage::RosterProposal { chain, link } => {
                let signature = self.inner.lock().await.sign_proposal(&chain, &link);
                match signature {
                    Some(signature) => self.send_devices(room_id, DevicesMessage::RosterSigned { version: link.version, signature }).await,
                    None => Ok(()),
                }
            }
            DevicesMessage::RosterSigned { version, signature } => self.on_signed(room_id, sender, version, signature).await,
            DevicesMessage::Secrets(secrets) => self.on_secrets(*secrets).await,
            DevicesMessage::Contacts { entries } => {
                self.merge_contacts(entries).await;
                Ok(())
            }
            DevicesMessage::JoinThese { rooms } => self.join_these(rooms).await,
            DevicesMessage::Answered { letter_id } => {
                let mut inner = self.inner.lock().await;
                inner.state.invitations.retain(|held| held.invitation.letter_id != letter_id);
                self.persist(&inner);
                Ok(())
            }
            DevicesMessage::Silenced { room_id, member, silenced } => {
                self.on_silenced(&room_id, member, silenced).await;
                Ok(())
            }
            DevicesMessage::Prefs { entries } => {
                self.merge_prefs(entries).await;
                Ok(())
            }
            DevicesMessage::Unknown => Ok(()),
        }
    }

    pub(crate) async fn send_devices(&self, room_id: &str, message: DevicesMessage) -> Result<(), SdkError> {
        self.send_envelope(room_id, &Envelope::Devices(message)).await.map(|_| ())
    }

    /// Tells this person's other devices, when it has any.
    pub(crate) async fn tell_devices(&self, message: DevicesMessage) {
        let Some(room_id) = self.inner.lock().await.devices_room() else { return };
        if let Err(error) = self.send_devices(&room_id, message).await {
            tracing::warn!("devices room: {error}");
        }
    }

    /// The new device signed its link: the roster grows, and it gets the person's secrets,
    /// contacts and direct chats, and the admin role of the devices room.
    async fn on_signed(&self, room_id: &str, sender: &str, version: u64, signature: Vec<u8>) -> Result<(), SdkError> {
        let (added, secrets, contacts, directs) = {
            let mut inner = self.inner.lock().await;
            let Some(added) = inner.complete(version, signature).filter(|added| added == sender) else { return Ok(()) };
            let card = inner.own_card()?;
            let directs: Vec<String> =
                inner.state.rooms.values().filter(|room| room.peer.is_some() && room.admin).map(|room| room.room_id.clone()).collect();
            for room_id in &directs {
                inner.expect_person(room_id, &card)?;
            }
            self.persist(&inner);
            let contacts = inner.state.contacts.entries.clone().into_iter().collect();
            (added, inner.secrets().ok_or_else(|| SdkError::State("no person".into()))?, contacts, directs)
        };
        self.send_devices(room_id, DevicesMessage::Secrets(Box::new(secrets))).await?;
        self.send_devices(room_id, DevicesMessage::Contacts { entries: contacts }).await?;
        for entries in self.all_prefs().await.chunks(buccanet_protocol::devices::PREFS_MAX) {
            self.send_devices(room_id, DevicesMessage::Prefs { entries: entries.to_vec() }).await?;
        }
        let mut rooms = Vec::new();
        for direct in directs {
            rooms.push(RoomInvite { invite: self.create_invite(&direct).await?, room_id: direct });
        }
        self.send_devices(room_id, DevicesMessage::JoinThese { rooms }).await?;
        self.set_admin(room_id, &added, true).await?;
        self.announce_cards().await;
        self.host.on_event(ClientEvent::DevicesUpdated { devices: self.devices().await });
        Ok(())
    }

    async fn on_secrets(&self, secrets: PersonSecrets) -> Result<(), SdkError> {
        let watch = {
            let mut inner = self.inner.lock().await;
            if !inner.adopt_secrets(secrets) {
                return Ok(());
            }
            self.persist(&inner);
            inner.mailbox_watch()
        };
        if let Some(watch) = watch {
            self.follow_mailbox(watch).await?;
        }
        self.announce_cards().await;
        self.host.on_event(ClientEvent::ContactsUpdated { contacts: self.contacts().await });
        self.host.on_event(ClientEvent::DevicesUpdated { devices: self.devices().await });
        Ok(())
    }

    async fn join_these(&self, rooms: Vec<RoomInvite>) -> Result<(), SdkError> {
        for room in rooms {
            let known = self.inner.lock().await.state.rooms.contains_key(&room.room_id);
            if !known && let Err(error) = self.join(&room.invite).await {
                tracing::warn!("room {}: {error}", room.room_id);
            }
        }
        Ok(())
    }

    /// Removes a device from the person: from its roster, its devices room and its direct chats,
    /// then renews the mailbox and the invite key the removed device knew.
    pub async fn unlink_device(&self, device_id: &str) -> Result<(), SdkError> {
        let (room_id, rooms) = {
            let mut inner = self.inner.lock().await;
            inner.remove_from_roster(device_id)?;
            let rooms: Vec<String> = inner
                .state
                .rooms
                .values()
                .filter(|room| room.admin && room.members.iter().any(|member| member.device_id == device_id))
                .map(|room| room.room_id.clone())
                .collect();
            self.persist(&inner);
            (inner.devices_room(), rooms)
        };
        self.renew_mailbox().await?;
        let secrets = self.inner.lock().await.secrets();
        if let (Some(room_id), Some(secrets)) = (room_id, secrets) {
            self.send_devices(&room_id, DevicesMessage::Secrets(Box::new(secrets))).await?;
        }
        for room in rooms {
            self.remove_member(&room, device_id).await?;
        }
        self.announce_cards().await;
        self.host.on_event(ClientEvent::DevicesUpdated { devices: self.devices().await });
        Ok(())
    }

    /// Opens a fresh mailbox under a fresh invite key, and deletes the old one.
    async fn renew_mailbox(&self) -> Result<(), SdkError> {
        let old = {
            let mut inner = self.inner.lock().await;
            let (private, public) = crypto::new_hpke_key().map_err(state_error)?;
            let person = inner.state.person.as_mut().ok_or_else(|| SdkError::State("no person".into()))?;
            person.invite = KeyPair { private, public };
            let old = person.mailbox.take();
            person.version += 1;
            self.persist(&inner);
            old
        };
        self.ensure_mailbox().await?;
        if let Some(old) = old {
            let _ = self.relay.delete_mailbox(&buccanet_protocol::mailbox::WatchMailbox { mailbox_id: old.id, secret: old.secret }).await;
        }
        Ok(())
    }
}

impl Inner {
    fn remove_from_roster(&mut self, device_id: &str) -> Result<(), SdkError> {
        if device_id == self.state.identity.device_id {
            return Err(SdkError::Invalid("unlink this device from another device of yours".into()));
        }
        self.append_removal(device_id)
    }

    /// Signs the roster link that removes a device, this one included, and makes it the person's.
    pub(crate) fn append_removal(&mut self, device_id: &str) -> Result<(), SdkError> {
        let me = self.state.identity.device_id.clone();
        let person = self.state.person.as_ref().ok_or_else(|| SdkError::State("no person".into()))?;
        let last = person.chain.last().ok_or_else(|| SdkError::State("the roster is empty".into()))?;
        let (version, prev) = (last.version + 1, last.hash());
        let change = RosterChange::Remove { device_id: device_id.to_string() };
        let signature = self.mls.sign(&RosterLink::signed_bytes(version, &prev, &change, &me))?;
        let mut chain = person.chain.clone();
        chain.push(RosterLink { version, prev, change, signer: me, signature, added_signature: None });
        verify_chain(&chain).map_err(|error| SdkError::Invalid(error.to_string()))?;
        if let Some(person) = self.state.person.as_mut() {
            person.chain = chain;
            person.version += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_code_follows_the_device_and_the_room() {
        let code = device_code(&[1; 32], "room");
        assert_eq!(code.len(), 7);
        assert_eq!(code, device_code(&[1; 32], "room"));
        assert_ne!(code, device_code(&[2; 32], "room"));
        assert_ne!(code, device_code(&[1; 32], "other"));
    }
}
