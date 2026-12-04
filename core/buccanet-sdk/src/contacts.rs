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
use crate::events::ClientEvent;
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
    /// True for a person that is a contact now.
    pub fn holds(&self, person_id: &str) -> bool {
        self.entries.get(person_id).is_some_and(|entry| !entry.removed)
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
    pub fn change(&mut self, person_id: &str, card: PersonCard, device_id: &str, removed: bool, blocked: bool) {
        self.lamport += 1;
        let entry = ContactEntry { card, lamport: self.lamport, changed_by: device_id.to_string(), removed, blocked };
        self.merge(person_id, entry);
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
    }
}

/// The card a contact link carries in its fragment, which a browser never sends to a server.
pub fn card_of_link(link: &str) -> Result<PersonCard, SdkError> {
    let encoded = link.split_once(LINK_PATH).map(|(_, card)| card).ok_or_else(|| SdkError::Invalid("this is not a contact link".into()))?;
    let bytes = URL_SAFE_NO_PAD.decode(encoded.trim()).map_err(|_| SdkError::Invalid("the contact link is damaged".into()))?;
    serde_json::from_slice(&bytes).map_err(|_| SdkError::Invalid("the contact link is damaged".into()))
}

impl Inner {
    pub(crate) fn contact_list(&self) -> Vec<Contact> {
        let entries = self.state.contacts.entries.iter().filter(|(_, entry)| !entry.removed);
        let mut contacts: Vec<Contact> = entries.map(|(person_id, entry)| contact_of(person_id, entry, &self.state.photos)).collect();
        contacts.sort_by_key(|contact| contact.name.to_lowercase());
        contacts
    }

    pub(crate) fn card_for(&self, person_id: &str) -> Result<PersonCard, SdkError> {
        let held = self.state.cards.get(person_id).or_else(|| self.state.contacts.entries.get(person_id).map(|entry| &entry.card));
        held.cloned().ok_or_else(|| SdkError::Invalid("this device has not met that person".into()))
    }
}

impl Client {
    pub async fn contacts(&self) -> Vec<Contact> {
        self.inner.lock().await.contact_list()
    }

    /// Adds a person met in a room.
    pub async fn add_contact(&self, person_id: &str) -> Result<Vec<Contact>, SdkError> {
        self.change_contact(person_id, false, false).await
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
        self.change_contact(&person_id, false, false).await
    }

    pub async fn remove_contact(&self, person_id: &str) -> Result<Vec<Contact>, SdkError> {
        self.change_contact(person_id, true, false).await
    }

    /// Blocks a person: its invitations are dropped, and it is no contact.
    pub async fn block(&self, person_id: &str) -> Result<Vec<Contact>, SdkError> {
        self.change_contact(person_id, true, true).await
    }

    async fn change_contact(&self, person_id: &str, removed: bool, blocked: bool) -> Result<Vec<Contact>, SdkError> {
        let (contacts, entry) = {
            let mut inner = self.inner.lock().await;
            let card = inner.card_for(person_id)?;
            let me = inner.state.identity.device_id.clone();
            inner.state.contacts.change(person_id, card, &me, removed, blocked);
            self.persist(&inner);
            (inner.contact_list(), inner.state.contacts.entries.get(person_id).cloned())
        };
        self.host.on_event(ClientEvent::ContactsUpdated { contacts: contacts.clone() });
        if let Some(entry) = entry {
            self.tell_devices(DevicesMessage::Contacts { entries: vec![(person_id.to_string(), entry)] }).await;
        }
        Ok(contacts)
    }

    /// Takes contact changes from another device of the person.
    pub(crate) async fn merge_contacts(&self, entries: Vec<(String, ContactEntry)>) {
        let contacts = {
            let mut inner = self.inner.lock().await;
            let mut changed = false;
            for (person_id, entry) in entries {
                changed |= inner.state.contacts.merge(&person_id, entry);
            }
            if !changed {
                return;
            }
            self.persist(&inner);
            inner.contact_list()
        };
        self.host.on_event(ClientEvent::ContactsUpdated { contacts });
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
        here.change("p", card("Ada"), "laptop", false, false);
        there.change("p", card("Ada"), "phone", false, false);
        there.change("p", card("Ada"), "phone", true, false);
        let (a, b) = (here.entries["p"].clone(), there.entries["p"].clone());
        here.merge("p", b.clone());
        there.merge("p", a.clone());
        assert_eq!(here.entries["p"], there.entries["p"]);
        assert!(!here.holds("p"), "the later removal wins on both devices");
        here.change("p", card("Ada"), "laptop", false, false);
        assert!(here.holds("p"), "a change after it counts over it");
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
