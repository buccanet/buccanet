//! Persons: this device's own, a roster that starts with this device and a card announced in each
//! of its rooms, and the cards of the people it meets, kept once they check out. A card tells
//! which devices are one person, and carries the keys that invite it.

use std::collections::{BTreeMap, BTreeSet};

use buccanet_protocol::certificate::DeviceCertificate;
use buccanet_protocol::crypto;
use buccanet_protocol::envelope::{CARDS_MAX, Envelope};
use buccanet_protocol::person::{PersonAbout, PersonCard, PersonDevice, RosterChange, RosterLink, extends, verify_chain};
use serde::{Deserialize, Serialize};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::state::KeyPair;
use crate::trust::pinned_key;

/// Person id to the newest card held for that person.
pub type Cards = BTreeMap<String, PersonCard>;

/// The person this device belongs to: its roster, the key invitations are sealed to, and the
/// version of what it says of itself, which rises with each change of the card.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnPerson {
    pub chain: Vec<RosterLink>,
    pub invite: KeyPair,
    pub version: u64,
    /// The sealed mailbox where invitations to this person wait, once opened on the relay.
    #[serde(default)]
    pub mailbox: Option<OwnMailbox>,
    /// The link proposed for a device being linked, until that device signs it.
    #[serde(default)]
    pub proposal: Option<RosterLink>,
    /// The relay's certificates of the person's other devices; a card carries one per device.
    #[serde(default)]
    pub certificates: Vec<DeviceCertificate>,
}

impl OwnPerson {
    /// The devices on this person's roster. The chain was checked before it was stored, so this
    /// replays its changes without checking the signatures again.
    pub fn device_ids(&self) -> BTreeSet<String> {
        let mut devices = BTreeSet::new();
        for link in &self.chain {
            match &link.change {
                RosterChange::Add { device } => devices.insert(device.device_id.clone()),
                RosterChange::Remove { device_id } => devices.remove(device_id),
            };
        }
        devices
    }
}

/// A mailbox's id and the secret that follows and empties it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnMailbox {
    #[serde(with = "buccanet_protocol::b64")]
    pub id: Vec<u8>,
    #[serde(with = "buccanet_protocol::b64")]
    pub secret: Vec<u8>,
}

fn crypto_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::State(format!("crypto: {error}"))
}

/// Which person each known device belongs to, this person's devices included, and which devices
/// are this person's.
pub struct KnownPersons {
    pub by_device: BTreeMap<String, String>,
    pub own: BTreeSet<String>,
    /// Devices the person checked by their safety number.
    pub verified: BTreeSet<String>,
    /// Persons with a mailbox, whom this device can invite into a room.
    pub invitable: BTreeSet<String>,
}

/// Which person each device of `cards` belongs to.
pub fn persons_of_devices(cards: &Cards) -> BTreeMap<String, String> {
    let mut persons = BTreeMap::new();
    for (person_id, card) in cards {
        if let Ok(roster) = verify_chain(&card.chain) {
            for device in roster.devices {
                persons.insert(device.device_id, person_id.clone());
            }
        }
    }
    persons
}

impl Inner {
    /// Starts this device's person: a roster with this device alone, and a fresh invite key.
    pub(crate) fn ensure_person(&mut self) -> Result<(), SdkError> {
        if self.state.person.is_some() {
            return Ok(());
        }
        let me = self.state.identity.device_id.clone();
        let change =
            RosterChange::Add { device: PersonDevice { device_id: me.clone(), public_key: self.state.identity.public_key.clone() } };
        let signature = self.mls.sign(&RosterLink::signed_bytes(0, &Vec::new(), &change, &me))?;
        let first = RosterLink { version: 0, prev: Vec::new(), change, signer: me, signature, added_signature: None };
        let (private, public) = crypto::new_hpke_key().map_err(crypto_error)?;
        self.state.person = Some(OwnPerson {
            chain: vec![first],
            invite: KeyPair { private, public },
            version: 1,
            mailbox: None,
            proposal: None,
            certificates: Vec::new(),
        });
        Ok(())
    }

    /// This device's person card, signed now.
    pub(crate) fn own_card(&self) -> Result<PersonCard, SdkError> {
        let person = self.state.person.as_ref().ok_or_else(|| SdkError::State("this device has no person yet".into()))?;
        let certificate = self.state.certificate.clone().ok_or_else(|| SdkError::State("this device has no relay certificate".into()))?;
        let roster = verify_chain(&person.chain).map_err(|error| SdkError::State(error.to_string()))?;
        let identity = &self.state.identity;
        let mut about = PersonAbout {
            person_id: roster.person_id.clone(),
            name: identity.name.clone(),
            kind: identity.kind,
            invite_key: person.invite.public.clone(),
            mailbox_id: person.mailbox.as_ref().map(|mailbox| mailbox.id.clone()),
            version: person.version,
            signer: identity.device_id.clone(),
            signature: Vec::new(),
        };
        about.signature = self.mls.sign(&about.signed_bytes())?;
        let listed = |known: &&DeviceCertificate| roster.device(&known.device_id).is_some() && known.device_id != certificate.device_id;
        let mut certificates: Vec<DeviceCertificate> = person.certificates.iter().filter(listed).cloned().collect();
        certificates.push(certificate);
        Ok(PersonCard { chain: person.chain.clone(), about, certificates })
    }

    /// Which person each device belongs to, among the cards held and this person's own devices.
    pub(crate) fn known_persons(&self) -> KnownPersons {
        let mut by_device = persons_of_devices(&self.state.cards);
        let own = self.own_devices();
        if let Some(person_id) = self.own_person_id() {
            by_device.extend(own.iter().map(|device_id| (device_id.clone(), person_id.clone())));
        }
        let with_mailbox =
            self.state.cards.iter().chain(self.state.contacts.entries.iter().map(|(person_id, entry)| (person_id, &entry.card)));
        let invitable = with_mailbox.filter(|(_, card)| card.about.mailbox_id.is_some()).map(|(person_id, _)| person_id.clone()).collect();
        KnownPersons { by_device, own, verified: self.state.prefs.verified(), invitable }
    }

    /// This device and the other devices of its person.
    pub(crate) fn own_devices(&self) -> BTreeSet<String> {
        let mut devices = self.state.person.as_ref().map(OwnPerson::device_ids).unwrap_or_default();
        devices.insert(self.state.identity.device_id.clone());
        devices
    }

    pub(crate) fn own_person_id(&self) -> Option<String> {
        let person = self.state.person.as_ref()?;
        verify_chain(&person.chain).ok().map(|roster| roster.person_id)
    }

    /// Keeps a card that checks out against the relay's certificate key and the keys pinned for
    /// its devices, and that only adds to the card held for its person. True when it was kept.
    pub(crate) fn adopt_card(&mut self, card: PersonCard) -> bool {
        let Some(keys) = self.state.relay.as_ref() else { return false };
        let Ok(roster) = card.verify(&keys.certificate_key) else { return false };
        let pins = &self.state.pins;
        if roster.devices.iter().any(|device| pinned_key(pins, &device.device_id).is_some_and(|key| key != device.public_key)) {
            return false;
        }
        if Some(&roster.person_id) == self.own_person_id().as_ref() {
            return false;
        }
        if let Some(held) = self.state.cards.get(&roster.person_id) {
            let newer = card.chain.len() > held.chain.len() || card.about.version > held.about.version;
            if !extends(&held.chain, &card.chain) || !newer {
                return false;
            }
        }
        self.state.cards.insert(roster.person_id, card);
        true
    }

    /// Forgets the cards of persons that share no room with this device and are not contacts.
    /// The other person of a direct chat this device still holds keeps their card, even once
    /// they left it: the chat names them and offers a new chat with them.
    pub(crate) fn forget_strangers(&mut self) {
        let met: BTreeSet<String> =
            self.state.rooms.values().flat_map(|room| room.members.iter().map(|member| member.device_id.clone())).collect();
        let peers: BTreeSet<String> = self.state.rooms.values().filter_map(|room| room.peer.clone()).collect();
        let contacts = &self.state.contacts;
        self.state.cards.retain(|person_id, card| {
            contacts.holds(person_id)
                || peers.contains(person_id)
                || verify_chain(&card.chain).is_ok_and(|roster| roster.devices.iter().any(|device| met.contains(&device.device_id)))
        });
    }
}

impl Client {
    /// Announces this device's card in a room, once per version.
    pub(crate) async fn announce_card(&self, room_id: &str) -> Result<(), SdkError> {
        let card = self.inner.lock().await.own_card()?;
        let version = card.about.version;
        self.send_envelope(room_id, &Envelope::Cards(vec![card])).await?;
        let mut inner = self.inner.lock().await;
        inner.room_mut(room_id)?.carded = version;
        self.persist(&inner);
        Ok(())
    }

    /// Announces this device's card in every room that has not seen its current version.
    pub(crate) async fn announce_cards(&self) {
        let rooms: Vec<String> = {
            let inner = self.inner.lock().await;
            let Some(version) = inner.state.person.as_ref().map(|person| person.version) else { return };
            inner.state.rooms.values().filter(|room| room.carded < version).map(|room| room.room_id.clone()).collect()
        };
        for room_id in rooms {
            if let Err(error) = self.announce_card(&room_id).await {
                tracing::warn!("card for room {room_id}: {error}");
            }
        }
    }

    /// Passes on the cards of a room's members, for a member the admin just let in.
    pub(crate) async fn share_cards(&self, room_id: &str) -> Result<(), SdkError> {
        let cards: Vec<PersonCard> = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let persons = persons_of_devices(&inner.state.cards);
            let wanted: BTreeSet<&String> = room.members.iter().filter_map(|member| persons.get(&member.device_id)).collect();
            let mut cards: Vec<PersonCard> = wanted.into_iter().filter_map(|person_id| inner.state.cards.get(person_id).cloned()).collect();
            cards.extend(inner.own_card().ok());
            cards
        };
        for chunk in cards.chunks(CARDS_MAX) {
            self.send_envelope(room_id, &Envelope::Cards(chunk.to_vec())).await?;
        }
        Ok(())
    }
}
