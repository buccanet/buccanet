//! Contacts: the persons the person here chose, each with its card. The list is a map where the
//! newest change of each person wins (its Lamport time, then the device that made it), so the
//! devices of one person can merge each other's changes in any order.

use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use buccanet_protocol::api::DeviceKind;
use buccanet_protocol::devices::DevicesMessage;
use buccanet_protocol::person::{PersonCard, verify_chain};
use serde::{Deserialize, Serialize};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::{ClientEvent, RoomInfo};
use crate::photos::Photos;

const LINK_PATH: &str = "/contact#";

pub use buccanet_protocol::devices::ContactEntry;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contacts {
    pub entries: BTreeMap<String, ContactEntry>,
    pub lamport: u64,
}

impl Contacts {
    /// True for a person that is a contact now: added, and not blocked.
    pub fn holds(&self, person_id: &str) -> bool {
        self.entries.get(person_id).is_some_and(|entry| !entry.removed && !entry.blocked)
    }

    /// True for a person whose invitations are dropped.
    pub fn blocks(&self, person_id: &str) -> bool {
        self.entries.get(person_id).is_some_and(|entry| entry.blocked)
    }

    /// Takes a change when it is newer than the one held for its person.
    pub fn merge(&mut self, person_id: &str, entry: ContactEntry) -> bool {
        self.lamport = self.lamport.max(entry.lamport);
        let newer = match self.entries.get(person_id) {
            Some(held) => (entry.lamport, &entry.changed_by) > (held.lamport, &held.changed_by),
            None => true,
        };
        if newer {
            self.entries.insert(person_id.to_string(), entry);
        }
        newer
    }

    /// A change made on this device, newer than every change it has seen.
    pub fn change(&mut self, person_id: &str, card: PersonCard, device_id: &str, change: ContactChange) {
        let (removed, blocked) = change.applied(self.entries.get(person_id));
        self.lamport += 1;
        let entry = ContactEntry { card, lamport: self.lamport, changed_by: device_id.to_string(), removed, blocked };
        self.merge(person_id, entry);
    }
}

/// What the person here does to another person's place in its contacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContactChange {
    Add,
    Remove,
    Block,
    Unblock,
}

impl ContactChange {
    /// The `removed` and `blocked` flags after the change. Adding takes the person in and lifts a
    /// block; removing keeps a block; blocking and unblocking keep the contact as it stood.
    fn applied(self, held: Option<&ContactEntry>) -> (bool, bool) {
        let (removed, blocked) = held.map_or((true, false), |entry| (entry.removed, entry.blocked));
        match self {
            Self::Add => (false, false),
            Self::Remove => (true, blocked),
            Self::Block => (removed, true),
            Self::Unblock => (removed, false),
        }
    }
}

/// A contact as apps show it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub person_id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub devices: Vec<String>,
    pub blocked: bool,
    /// The photo id of the first of the person's devices that has one.
    #[serde(default)]
    pub photo: Option<String>,
    /// The person has a mailbox, so it can be invited into a room; pickers show the others as
    /// not reachable yet.
    #[serde(default)]
    pub invitable: bool,
}

fn contact_of(person_id: &str, entry: &ContactEntry, photos: &Photos) -> Contact {
    let devices: Vec<String> = verify_chain(&entry.card.chain)
        .map(|roster| roster.devices.into_iter().map(|device| device.device_id).collect())
        .unwrap_or_default();
    let photo = devices.iter().find_map(|device_id| photos.id_of(device_id));
    Contact {
        person_id: person_id.to_string(),
        name: entry.card.about.name.clone(),
        kind: entry.card.about.kind,
        devices,
        blocked: entry.blocked,
        photo,
        invitable: entry.card.about.mailbox_id.is_some(),
    }
}

/// The card a contact link carries in its fragment, which a browser never sends to a server.
pub fn card_of_link(link: &str) -> Result<PersonCard, SdkError> {
    let encoded = link.split_once(LINK_PATH).map(|(_, card)| card).ok_or_else(|| SdkError::Invalid("this is not a contact link".into()))?;
    let bytes = URL_SAFE_NO_PAD.decode(encoded.trim()).map_err(|_| SdkError::Invalid("the contact link is damaged".into()))?;
    serde_json::from_slice(&bytes).map_err(|_| SdkError::Invalid("the contact link is damaged".into()))
}

impl Inner {
    /// The persons that are contacts now, by name.
    pub(crate) fn contact_list(&self) -> Vec<Contact> {
        self.contacts_where(|person_id| self.state.contacts.holds(person_id))
    }

    /// The persons blocked, by name, whether or not they were contacts before.
    pub(crate) fn blocked_list(&self) -> Vec<Contact> {
        self.contacts_where(|person_id| self.state.contacts.blocks(person_id))
    }

    fn contacts_where(&self, wanted: impl Fn(&str) -> bool) -> Vec<Contact> {
        let entries = self.state.contacts.entries.iter().filter(|(person_id, _)| wanted(person_id));
        let mut contacts: Vec<Contact> = entries.map(|(person_id, entry)| contact_of(person_id, entry, &self.state.photos)).collect();
        contacts.sort_by_key(|contact| contact.name.to_lowercase());
        contacts
    }

    /// The card of a person this device can invite: known, with a mailbox.
    pub(crate) fn invitable_card(&self, person_id: &str) -> Result<PersonCard, SdkError> {
        let card = self.card_for(person_id)?;
        match card.about.mailbox_id {
            Some(_) => Ok(card),
            None => Err(SdkError::Invalid(format!("{} has no mailbox yet, so cannot be invited", card.about.name))),
        }
    }

    /// Marks the direct chats whose other person is not a contact, and returns those that changed.
    pub(crate) fn mark_strangers(&mut self) -> Vec<RoomInfo> {
        let contacts = &self.state.contacts;
        let mut changed = Vec::new();
        for room in self.state.rooms.values_mut() {
            let stranger = room.peer.as_deref().is_some_and(|peer| !contacts.holds(peer));
            if room.stranger != stranger {
                room.stranger = stranger;
                changed.push(room.info());
            }
        }
        changed
    }

    pub(crate) fn card_for(&self, person_id: &str) -> Result<PersonCard, SdkError> {
        let held = self.state.cards.get(person_id).or_else(|| self.state.contacts.entries.get(person_id).map(|entry| &entry.card));
        held.cloned().ok_or_else(|| SdkError::Invalid("this device has not met that person".into()))
    }
}

impl Client {
    /// The persons chosen as contacts. It leaves out the persons blocked, which `blocked` lists.
    pub async fn contacts(&self) -> Vec<Contact> {
        self.inner.lock().await.contact_list()
    }

    /// The persons blocked, each with `blocked` set, whether or not they were contacts.
    pub async fn blocked(&self) -> Vec<Contact> {
        self.inner.lock().await.blocked_list()
    }

    /// Adds a person met in a room. Adding a blocked person lifts the block.
    pub async fn add_contact(&self, person_id: &str) -> Result<Vec<Contact>, SdkError> {
        self.change_contact(person_id, ContactChange::Add).await
    }

    /// Adds the person of a contact link, once its card checks out.
    pub async fn add_contact_link(&self, link: &str) -> Result<Vec<Contact>, SdkError> {
        self.add_card(card_of_link(link)?).await
    }

    /// Adds the person of a card handed over outside a room, a contact link or a friend name,
    /// once the card checks out.
    pub(crate) async fn add_card(&self, card: PersonCard) -> Result<Vec<Contact>, SdkError> {
        let person_id = card.about.person_id.clone();
        {
            let mut inner = self.inner.lock().await;
            let certificate_key = inner.relay_keys()?.certificate_key.clone();
            card.verify(&certificate_key).map_err(|error| SdkError::Invalid(error.to_string()))?;
            inner.adopt_card(card);
        }
        self.change_contact(&person_id, ContactChange::Add).await
    }

    /// Removes a contact. A blocked person stays blocked.
    pub async fn remove_contact(&self, person_id: &str) -> Result<Vec<Contact>, SdkError> {
        self.change_contact(person_id, ContactChange::Remove).await
    }

    /// Blocks a person: its invitations are dropped, and it leaves the contacts until unblocked.
    pub async fn block(&self, person_id: &str) -> Result<Vec<Contact>, SdkError> {
        self.change_contact(person_id, ContactChange::Block).await
    }

    /// Lifts a block on every device of the person. A person that was a contact when blocked is
    /// one again. Anyone else stays out of the contacts, and its next invitation waits for an answer.
    pub async fn unblock(&self, person_id: &str) -> Result<Vec<Contact>, SdkError> {
        if !self.inner.lock().await.state.contacts.blocks(person_id) {
            return Err(SdkError::Invalid("that person is not blocked".into()));
        }
        self.change_contact(person_id, ContactChange::Unblock).await
    }

    async fn change_contact(&self, person_id: &str, change: ContactChange) -> Result<Vec<Contact>, SdkError> {
        let (contacts, entry, rooms) = {
            let mut inner = self.inner.lock().await;
            let card = inner.card_for(person_id)?;
            let me = inner.state.identity.device_id.clone();
            inner.state.contacts.change(person_id, card, &me, change);
            let rooms = inner.mark_strangers();
            self.persist(&inner);
            (inner.contact_list(), inner.state.contacts.entries.get(person_id).cloned(), rooms)
        };
        self.host.on_event(ClientEvent::ContactsUpdated { contacts: contacts.clone() });
        rooms.into_iter().for_each(|room| self.host.on_event(ClientEvent::RoomUpdated { room }));
        if let Some(entry) = entry {
            self.tell_devices(DevicesMessage::Contacts { entries: vec![(person_id.to_string(), entry)] }).await;
        }
        self.contacts_moved().await;
        Ok(contacts)
    }

    /// Takes contact changes from another device of the person.
    pub(crate) async fn merge_contacts(&self, entries: Vec<(String, ContactEntry)>) {
        let (contacts, rooms) = {
            let mut inner = self.inner.lock().await;
            let mut changed = false;
            for (person_id, entry) in entries {
                changed |= inner.state.contacts.merge(&person_id, entry);
            }
            if !changed {
                return;
            }
            let rooms = inner.mark_strangers();
            self.persist(&inner);
            (inner.contact_list(), rooms)
        };
        self.host.on_event(ClientEvent::ContactsUpdated { contacts });
        rooms.into_iter().for_each(|room| self.host.on_event(ClientEvent::RoomUpdated { room }));
        self.contacts_moved().await;
    }

    /// The contacts changed, and with them the rooms a photo limited to contacts reaches.
    async fn contacts_moved(&self) {
        if let Err(error) = self.announce_photos().await {
            tracing::warn!("photo: {error}");
        }
    }

    /// The link that adds this person as a contact: its card, in the fragment.
    pub async fn contact_link(&self) -> Result<String, SdkError> {
        // The card names the mailbox invitations reach, so a device opens it before handing one out.
        self.ready().await?;
        self.ensure_mailbox().await?;
        let inner = self.inner.lock().await;
        let card = inner.own_card()?;
        let encoded = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&card).map_err(|error| SdkError::State(error.to_string()))?);
        Ok(format!("{}{LINK_PATH}{encoded}", inner.state.identity.relay_url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str) -> PersonCard {
        serde_json::from_value(serde_json::json!({
            "chain": [],
            "about": { "personId": "p", "name": name, "kind": "human", "inviteKey": "AA", "version": 1, "signer": "d", "signature": "AA" },
            "certificates": []
        }))
        .unwrap()
    }

    #[test]
    fn the_newest_change_wins_in_any_order() {
        let mut here = Contacts::default();
        let mut there = Contacts::default();
        here.change("p", card("Ada"), "laptop", ContactChange::Add);
        there.change("p", card("Ada"), "phone", ContactChange::Add);
        there.change("p", card("Ada"), "phone", ContactChange::Remove);
        let (a, b) = (here.entries["p"].clone(), there.entries["p"].clone());
        here.merge("p", b.clone());
        there.merge("p", a.clone());
        assert_eq!(here.entries["p"], there.entries["p"]);
        assert!(!here.holds("p"), "the later removal wins on both devices");
        here.change("p", card("Ada"), "laptop", ContactChange::Add);
        assert!(here.holds("p"), "a change after it counts over it");
    }

    /// Hands the entry `from` holds for `p` to `to`.
    fn tell(from: &Contacts, to: &mut Contacts) -> bool {
        to.merge("p", from.entries["p"].clone())
    }

    #[test]
    fn a_block_and_its_lifting_reach_every_device_and_restore_the_contact() {
        let (mut laptop, mut phone) = (Contacts::default(), Contacts::default());
        laptop.change("p", card("Ada"), "laptop", ContactChange::Add);
        tell(&laptop, &mut phone);
        laptop.change("p", card("Ada"), "laptop", ContactChange::Block);
        tell(&laptop, &mut phone);
        assert!(phone.blocks("p") && !phone.holds("p"), "the phone takes the block");
        phone.change("p", card("Ada"), "phone", ContactChange::Unblock);
        tell(&phone, &mut laptop);
        for device in [&laptop, &phone] {
            assert!(!device.blocks("p") && device.holds("p"), "a contact before the block is one again");
        }
        // The block arrives after its lifting: it is older, so it changes nothing.
        let (mut late, mut early) = (Contacts::default(), Contacts::default());
        late.change("p", card("Ada"), "laptop", ContactChange::Block);
        early.merge("p", late.entries["p"].clone());
        early.change("p", card("Ada"), "phone", ContactChange::Unblock);
        assert!(!tell(&late, &mut early), "an older block loses to the unblock made after it");
        assert!(tell(&early, &mut late) && !late.blocks("p"));
    }

    #[test]
    fn a_block_and_an_unblock_made_at_once_settle_the_same_way_everywhere() {
        let (mut laptop, mut phone) = (Contacts::default(), Contacts::default());
        laptop.change("p", card("Ada"), "laptop", ContactChange::Add);
        tell(&laptop, &mut phone);
        // Both devices change the person at the same Lamport time, before either hears of the other.
        laptop.change("p", card("Ada"), "laptop", ContactChange::Block);
        phone.change("p", card("Ada"), "phone", ContactChange::Unblock);
        let (from_laptop, from_phone) = (laptop.entries["p"].clone(), phone.entries["p"].clone());
        assert_eq!(from_laptop.lamport, from_phone.lamport);
        laptop.merge("p", from_phone);
        phone.merge("p", from_laptop);
        assert_eq!(laptop.entries["p"], phone.entries["p"]);
        assert!(phone.holds("p") && !phone.blocks("p"), "the tie goes to the greater device id on both devices");
        // A block made after that lamport counts over it everywhere.
        laptop.change("p", card("Ada"), "laptop", ContactChange::Block);
        assert!(tell(&laptop, &mut phone) && phone.blocks("p"));
    }

    #[test]
    fn unblocking_never_adds_a_person_that_was_no_contact() {
        let mut contacts = Contacts::default();
        contacts.change("p", card("Ada"), "laptop", ContactChange::Block);
        contacts.change("p", card("Ada"), "laptop", ContactChange::Unblock);
        assert!(!contacts.holds("p") && !contacts.blocks("p"));
        // A block written before `removed` and `blocked` were apart set both: lifting it leaves the person out.
        let mut older = card_entry(true, true);
        older.lamport = 1;
        contacts.merge("q", older);
        contacts.change("q", card("Bo"), "laptop", ContactChange::Unblock);
        assert!(!contacts.holds("q") && !contacts.blocks("q"));
    }

    #[test]
    fn removing_a_blocked_person_keeps_the_block_and_adding_lifts_it() {
        let mut contacts = Contacts::default();
        contacts.change("p", card("Ada"), "laptop", ContactChange::Add);
        contacts.change("p", card("Ada"), "laptop", ContactChange::Block);
        contacts.change("p", card("Ada"), "laptop", ContactChange::Remove);
        assert!(contacts.blocks("p"));
        contacts.change("p", card("Ada"), "laptop", ContactChange::Unblock);
        assert!(!contacts.holds("p"), "the removal made while blocked stands");
        contacts.change("p", card("Ada"), "laptop", ContactChange::Block);
        contacts.change("p", card("Ada"), "laptop", ContactChange::Add);
        assert!(contacts.holds("p") && !contacts.blocks("p"));
    }

    fn card_entry(removed: bool, blocked: bool) -> ContactEntry {
        ContactEntry { card: card("Bo"), lamport: 0, changed_by: "old".into(), removed, blocked }
    }

    #[test]
    fn a_contact_link_carries_the_card_in_its_fragment() {
        let encoded = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&card("Ada")).unwrap());
        let link = format!("https://app.buccanet.com{LINK_PATH}{encoded}");
        assert_eq!(card_of_link(&link).unwrap().about.name, "Ada");
        assert!(card_of_link("https://app.buccanet.com/join/x").is_err());
        assert!(card_of_link("https://app.buccanet.com/contact#@@").is_err());
    }
}
