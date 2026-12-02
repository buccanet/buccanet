//! Persons: the devices of one person, as a chain of signed links (its roster), and the card that
//! carries the roster with the person's name and the keys that reach it. The person id is the
//! hash of the first link. A link is signed by a device listed before it, and a device added is
//! co-signed by the new device itself, so nobody can claim another person's device, and a device
//! removed cannot extend the chain.

use serde::{Deserialize, Serialize};

use crate::api::DeviceKind;
use crate::certificate::DeviceCertificate;
use crate::crypto::{self, sha256};

const ROSTER_LABEL: &[u8] = b"buccanet roster v1\0";
const ABOUT_LABEL: &[u8] = b"buccanet person v1\0";
/// Links one roster holds at most, which keeps a card small.
pub const ROSTER_LINKS_MAX: usize = 64;
pub const PERSON_NAME_MAX_CHARS: usize = 60;

/// A device of a person: its id and the signing key of its MLS leaves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonDevice {
    pub device_id: String,
    #[serde(with = "crate::b64")]
    pub public_key: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RosterChange {
    Add {
        device: PersonDevice,
    },
    #[serde(rename_all = "camelCase")]
    Remove {
        device_id: String,
    },
}

/// What a link's signer signs.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkContent<'a> {
    version: u64,
    #[serde(with = "crate::b64")]
    prev: &'a Vec<u8>,
    change: &'a RosterChange,
    signer: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RosterLink {
    pub version: u64,
    /// The hash of the link before, empty for the first.
    #[serde(with = "crate::b64")]
    pub prev: Vec<u8>,
    pub change: RosterChange,
    pub signer: String,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
    /// The added device's own signature over the same bytes, on every Add but the first.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::b64::option")]
    pub added_signature: Option<Vec<u8>>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PersonError {
    #[error("the person's devices do not check out: {0}")]
    Roster(String),
    #[error("the person's card does not check out: {0}")]
    Card(String),
}

fn roster_error(reason: impl Into<String>) -> PersonError {
    PersonError::Roster(reason.into())
}

impl RosterLink {
    /// The bytes the signer, and the added device, sign.
    pub fn signed_bytes(version: u64, prev: &Vec<u8>, change: &RosterChange, signer: &str) -> Vec<u8> {
        let content = LinkContent { version, prev, change, signer };
        [ROSTER_LABEL, &serde_json::to_vec(&content).expect("a roster link always serializes")].concat()
    }

    fn content(&self) -> Vec<u8> {
        Self::signed_bytes(self.version, &self.prev, &self.change, &self.signer)
    }

    /// The hash the next link names as `prev`.
    pub fn hash(&self) -> Vec<u8> {
        sha256(&[self.content(), self.signature.clone()].concat())
    }
}

/// The devices a roster lists after its last link, and what names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roster {
    pub person_id: String,
    pub devices: Vec<PersonDevice>,
    pub version: u64,
}

impl Roster {
    pub fn device(&self, device_id: &str) -> Option<&PersonDevice> {
        self.devices.iter().find(|device| device.device_id == device_id)
    }
}

/// Checks a chain from its first link and returns the roster it ends with.
pub fn verify_chain(chain: &[RosterLink]) -> Result<Roster, PersonError> {
    let (first, rest) = chain.split_first().ok_or_else(|| roster_error("it has no link"))?;
    if chain.len() > ROSTER_LINKS_MAX {
        return Err(roster_error(format!("it holds more than {ROSTER_LINKS_MAX} links")));
    }
    let RosterChange::Add { device } = &first.change else { return Err(roster_error("it does not start with a device")) };
    if first.version != 0 || !first.prev.is_empty() || first.signer != device.device_id || first.added_signature.is_some() {
        return Err(roster_error("its first link is malformed"));
    }
    crypto::verify(&device.public_key, &first.content(), &first.signature)
        .map_err(|_| roster_error("its first link is not signed by its device"))?;
    let mut roster = Roster { person_id: crate::b64::encode(&first.hash()), devices: vec![device.clone()], version: 0 };
    let mut previous = first;
    for link in rest {
        apply(&mut roster, previous, link)?;
        previous = link;
    }
    Ok(roster)
}

fn apply(roster: &mut Roster, previous: &RosterLink, link: &RosterLink) -> Result<(), PersonError> {
    if link.version != previous.version + 1 || link.prev != previous.hash() {
        return Err(roster_error(format!("link {} does not follow the one before", link.version)));
    }
    let signer =
        roster.device(&link.signer).ok_or_else(|| roster_error(format!("link {} is signed by a device not listed", link.version)))?;
    crypto::verify(&signer.public_key, &link.content(), &link.signature)
        .map_err(|_| roster_error(format!("link {} has a bad signature", link.version)))?;
    match &link.change {
        RosterChange::Add { device } => {
            if roster.device(&device.device_id).is_some() {
                return Err(roster_error(format!("link {} adds a device already listed", link.version)));
            }
            let own = link
                .added_signature
                .as_deref()
                .ok_or_else(|| roster_error(format!("link {} lacks the new device's signature", link.version)))?;
            crypto::verify(&device.public_key, &link.content(), own)
                .map_err(|_| roster_error(format!("link {} is not signed by the device it adds", link.version)))?;
            roster.devices.push(device.clone());
        }
        RosterChange::Remove { device_id } => {
            if roster.device(device_id).is_none() || roster.devices.len() == 1 {
                return Err(roster_error(format!("link {} removes a device not listed, or the last one", link.version)));
            }
            roster.devices.retain(|device| &device.device_id != device_id);
        }
    }
    roster.version = link.version;
    Ok(())
}

/// True when `next` starts with every link of `held`, so it only adds to what is known.
pub fn extends(held: &[RosterLink], next: &[RosterLink]) -> bool {
    next.len() >= held.len() && next[..held.len()] == *held
}

/// What a person says of itself: its name and kind, and the keys that reach it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonAbout {
    pub person_id: String,
    pub name: String,
    pub kind: DeviceKind,
    /// HPKE key invitations to this person are sealed to.
    #[serde(with = "crate::b64")]
    pub invite_key: Vec<u8>,
    /// The sealed mailbox where invitations wait, once the person has one.
    #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::b64::option")]
    pub mailbox_id: Option<Vec<u8>>,
    /// Rises with each change, so the newest wins.
    pub version: u64,
    pub signer: String,
    #[serde(with = "crate::b64")]
    pub signature: Vec<u8>,
}

impl PersonAbout {
    pub fn signed_bytes(&self) -> Vec<u8> {
        let content = (
            &self.person_id,
            &self.name,
            self.kind,
            crate::b64::encode(&self.invite_key),
            self.mailbox_id.as_ref().map(|id| crate::b64::encode(id)),
            self.version,
            &self.signer,
        );
        [ABOUT_LABEL, &serde_json::to_vec(&content).expect("a person always serializes")].concat()
    }
}

/// A person as others hold it: its roster, what it says of itself, and the relay's certificate
/// of each of its devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonCard {
    pub chain: Vec<RosterLink>,
    pub about: PersonAbout,
    pub certificates: Vec<DeviceCertificate>,
}

impl PersonCard {
    /// Checks the roster, the signature of what the person says, and that the relay certified
    /// each device under `certificate_key`. Returns the roster.
    pub fn verify(&self, certificate_key: &[u8]) -> Result<Roster, PersonError> {
        let roster = verify_chain(&self.chain)?;
        let about = &self.about;
        if about.person_id != roster.person_id {
            return Err(PersonError::Card("it names another person".into()));
        }
        if about.name.trim().is_empty() || about.name.chars().count() > PERSON_NAME_MAX_CHARS {
            return Err(PersonError::Card("its name is empty or too long".into()));
        }
        let signer = roster.device(&about.signer).ok_or_else(|| PersonError::Card("it is signed by a device not listed".into()))?;
        crypto::verify(&signer.public_key, &about.signed_bytes(), &about.signature)
            .map_err(|_| PersonError::Card("its signature does not check out".into()))?;
        for device in &roster.devices {
            let certified = self.certificates.iter().any(|certificate| {
                certificate.device_id == device.device_id
                    && certificate.public_key == device.public_key
                    && certificate.check(certificate_key).is_ok()
            });
            if !certified {
                return Err(PersonError::Card(format!("the relay did not certify device {}", device.device_id)));
            }
        }
        Ok(roster)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{new_signing_key, sign};

    struct Device {
        id: String,
        private: Vec<u8>,
        public: Vec<u8>,
    }

    fn device(id: &str) -> Device {
        let (private, public) = new_signing_key().unwrap();
        Device { id: id.into(), private, public }
    }

    fn of(device: &Device) -> PersonDevice {
        PersonDevice { device_id: device.id.clone(), public_key: device.public.clone() }
    }

    fn first(device: &Device) -> RosterLink {
        let change = RosterChange::Add { device: of(device) };
        let signature = sign(&device.private, &RosterLink::signed_bytes(0, &Vec::new(), &change, &device.id)).unwrap();
        RosterLink { version: 0, prev: Vec::new(), change, signer: device.id.clone(), signature, added_signature: None }
    }

    fn next(previous: &RosterLink, signer: &Device, change: RosterChange, added: Option<&Device>) -> RosterLink {
        let (version, prev) = (previous.version + 1, previous.hash());
        let bytes = RosterLink::signed_bytes(version, &prev, &change, &signer.id);
        let added_signature = added.map(|device| sign(&device.private, &bytes).unwrap());
        RosterLink { version, prev, change, signer: signer.id.clone(), signature: sign(&signer.private, &bytes).unwrap(), added_signature }
    }

    #[test]
    fn a_roster_grows_and_shrinks_by_signed_links() {
        let (laptop, phone) = (device("laptop"), device("phone"));
        let genesis = first(&laptop);
        let add = next(&genesis, &laptop, RosterChange::Add { device: of(&phone) }, Some(&phone));
        let remove = next(&add, &phone, RosterChange::Remove { device_id: "laptop".into() }, None);
        let chain = vec![genesis.clone(), add.clone(), remove.clone()];
        let roster = verify_chain(&chain).unwrap();
        assert_eq!(roster.devices, vec![of(&phone)]);
        assert_eq!(roster.person_id, verify_chain(std::slice::from_ref(&genesis)).unwrap().person_id, "the person keeps its id");
        assert!(extends(&chain[..2], &chain));
        assert!(!extends(&chain, &chain[..2]));
    }

    #[test]
    fn a_removed_device_cannot_extend_the_chain_and_nobody_claims_another_device() {
        let (laptop, phone, stranger) = (device("laptop"), device("phone"), device("stranger"));
        let genesis = first(&laptop);
        let add = next(&genesis, &laptop, RosterChange::Add { device: of(&phone) }, Some(&phone));
        let remove = next(&add, &phone, RosterChange::Remove { device_id: "laptop".into() }, None);
        let by_removed = next(&remove, &laptop, RosterChange::Add { device: of(&stranger) }, Some(&stranger));
        assert!(verify_chain(&[genesis.clone(), add.clone(), remove, by_removed]).is_err());
        let unsigned_by_new = next(&genesis, &laptop, RosterChange::Add { device: of(&stranger) }, None);
        assert!(verify_chain(&[genesis.clone(), unsigned_by_new]).is_err());
        let wrong_new = next(&genesis, &laptop, RosterChange::Add { device: of(&stranger) }, Some(&phone));
        assert!(verify_chain(&[genesis.clone(), wrong_new]).is_err());
        let fork = next(&genesis, &laptop, RosterChange::Add { device: of(&phone) }, Some(&phone));
        let mut skipped = next(&fork, &laptop, RosterChange::Remove { device_id: "phone".into() }, None);
        skipped.prev = genesis.hash();
        assert!(verify_chain(&[genesis, fork, skipped]).is_err(), "a link must name the one before");
    }

    #[test]
    fn a_card_holds_when_its_person_signed_it_and_the_relay_certified_its_devices() {
        let (relay_private, relay_public) = new_signing_key().unwrap();
        let laptop = device("laptop");
        let chain = vec![first(&laptop)];
        let roster = verify_chain(&chain).unwrap();
        let (_, invite_key) = crate::crypto::new_hpke_key().unwrap();
        let mut about = PersonAbout {
            person_id: roster.person_id.clone(),
            name: "Ada".into(),
            kind: DeviceKind::Human,
            invite_key,
            mailbox_id: None,
            version: 1,
            signer: "laptop".into(),
            signature: Vec::new(),
        };
        about.signature = sign(&laptop.private, &about.signed_bytes()).unwrap();
        let certificate = DeviceCertificate::issue(&relay_private, "laptop", &laptop.public).unwrap();
        let card = PersonCard { chain, about, certificates: vec![certificate] };
        assert_eq!(card.verify(&relay_public).unwrap().person_id, roster.person_id);
        let mut renamed = card.clone();
        renamed.about.name = "Eve".into();
        assert!(renamed.verify(&relay_public).is_err());
        let uncertified = PersonCard { certificates: Vec::new(), ..card.clone() };
        assert!(uncertified.verify(&relay_public).is_err());
        let (_, other_relay) = new_signing_key().unwrap();
        assert!(card.verify(&other_relay).is_err());
    }
}
