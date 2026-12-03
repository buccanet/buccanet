//! Profile photos: this device's own, signed and announced in each of its rooms, and other
//! members' photos, kept once their signature checks against the signing key of the device's
//! leaf in the room's MLS tree, the key this device pinned for it. The devices of one person
//! show one photo: a device takes the photo another device of its person chose.

use std::collections::{BTreeMap, BTreeSet};

use buccanet_protocol::photo::{Photo, content_id};
use serde::{Deserialize, Serialize};

use crate::error::SdkError;
use crate::mls::{Leaf, MlsEngine};

/// Image bytes the device keeps for other devices. Photos travel in the state blob the host
/// saves after each change, so the oldest arrivals go first past this budget.
pub const PHOTOS_BUDGET_BYTES: usize = 2 * 1024 * 1024;

/// A checked photo, with the id apps know it by and when it arrived.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldPhoto {
    pub photo: Photo,
    /// The hex SHA-256 of the image; none for a removed photo.
    pub id: Option<String>,
    pub arrival: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Photos {
    /// Device id to the newest checked photo of that device, this device's own included.
    pub held: BTreeMap<String, HeldPhoto>,
    /// Counts the photos kept, so the budget drops the oldest arrivals first.
    pub arrivals: u64,
    /// The highest version a device of this person gave its photo, so this device's next
    /// version counts above every one its other devices used.
    pub clock: u64,
}

/// What a device does with the photo of another device of its person.
#[derive(Debug, PartialEq, Eq)]
pub enum SiblingPhoto {
    /// Takes the image as its own photo, at this version.
    Adopt(u64),
    /// Keeps its own photo: the same image, or an older change.
    Keep,
}

impl Photos {
    pub fn id_of(&self, device_id: &str) -> Option<String> {
        self.held.get(device_id).and_then(|held| held.id.clone())
    }

    pub fn version_of(&self, device_id: &str) -> u64 {
        self.held.get(device_id).map_or(0, |held| held.photo.version)
    }

    pub fn bytes_of(&self, id: &str) -> Option<Vec<u8>> {
        self.held.values().find(|held| held.id.as_deref() == Some(id)).map(|held| held.photo.bytes.clone())
    }

    /// True when `photo` is newer than the one held for its device.
    pub fn newer(&self, photo: &Photo) -> bool {
        self.held.get(&photo.device_id).is_none_or(|held| held.photo.version < photo.version)
    }

    /// Keeps a checked photo when it is newer than the one held. True when it was kept.
    pub fn keep(&mut self, photo: Photo) -> bool {
        if !self.newer(&photo) {
            return false;
        }
        self.arrivals += 1;
        let id = (!photo.removed()).then(|| content_id(&photo.bytes));
        self.held.insert(photo.device_id.clone(), HeldPhoto { photo, id, arrival: self.arrivals });
        true
    }

    /// The version of this device's next photo, above every version its person's devices used.
    pub fn next_version(&self, me: &str) -> u64 {
        self.version_of(me).max(self.clock) + 1
    }

    /// Decides on the photo of another device of this person, and counts its version.
    pub fn take_sibling(&mut self, me: &str, photo: &Photo) -> SiblingPhoto {
        let own = self.held.get(me).map(|held| (held.photo.version, held.photo.bytes.as_slice()));
        let (version, bytes) = own.unwrap_or((0, &[]));
        let newer = (photo.version, photo.device_id.as_str()) > (version, me);
        // The copy takes the sibling's version, so the sibling's next change counts above it. On a
        // tie it takes one more, above this device's own; the sibling, with the larger id, wins that tie again.
        let decision = if bytes != photo.bytes.as_slice() && newer {
            SiblingPhoto::Adopt(if photo.version > version { photo.version } else { photo.version + 1 })
        } else {
            SiblingPhoto::Keep
        };
        self.clock = self.clock.max(photo.version);
        decision
    }

    /// Drops the oldest images of other devices past the budget. Returns the devices dropped.
    pub fn trim(&mut self, me: &str) -> Vec<String> {
        let mut total: usize = self.held.values().map(|held| held.photo.bytes.len()).sum();
        let mut oldest: Vec<(u64, String)> = self
            .held
            .iter()
            .filter(|(device_id, held)| device_id.as_str() != me && !held.photo.removed())
            .map(|(device_id, held)| (held.arrival, device_id.clone()))
            .collect();
        oldest.sort();
        let mut dropped = Vec::new();
        for (_, device_id) in oldest {
            if total <= PHOTOS_BUDGET_BYTES {
                break;
            }
            if let Some(held) = self.held.remove(&device_id) {
                total -= held.photo.bytes.len();
                dropped.push(device_id);
            }
        }
        dropped
    }

    /// Forgets the photos of devices that share no room with this device any more.
    pub fn retain(&mut self, present: &BTreeSet<&str>) {
        self.held.retain(|device_id, _| present.contains(device_id.as_str()));
    }
}

/// True when the photo is signed by the key of its device's leaf in `leaves`.
pub fn verified(mls: &MlsEngine, leaves: &[Leaf], photo: &Photo) -> bool {
    let Some(leaf) = leaves.iter().find(|leaf| leaf.device_id == photo.device_id) else { return false };
    mls.verify(&photo.content(), &leaf.signature_key, &photo.signature)
}

/// This device's photo at `version`, signed with its MLS signing key. Empty bytes remove it.
pub fn sign_own(mls: &MlsEngine, device_id: &str, version: u64, bytes: Vec<u8>) -> Result<Photo, SdkError> {
    let signature = mls.sign(&Photo::signed_bytes(device_id, version, &bytes))?;
    Ok(Photo { device_id: device_id.to_string(), version, bytes, signature })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(id: &str) -> MlsEngine {
        MlsEngine::new(id, MlsEngine::new_signer().unwrap()).unwrap()
    }

    fn image(fill: u8, len: usize) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8, 0xFF];
        bytes.resize(len, fill);
        bytes
    }

    #[test]
    fn keeps_photos_signed_by_the_leaf_key_and_newer_than_held() {
        let (ada, eve) = (engine("ada"), engine("eve"));
        let leaves = [Leaf { device_id: "ada".into(), signature_key: ada.public_key() }];
        let mut photos = Photos::default();
        let forged = sign_own(&eve, "ada", 5, image(1, 10)).unwrap();
        assert!(!verified(&eve, &leaves, &forged));
        let first = sign_own(&ada, "ada", 1, image(1, 10)).unwrap();
        assert!(verified(&eve, &leaves, &first) && photos.keep(first.clone()));
        assert!(!photos.keep(first.clone()), "a version already held is not taken again");
        let tampered = Photo { version: 2, ..first.clone() };
        assert!(!verified(&eve, &leaves, &tampered));
        let id = photos.id_of("ada").unwrap();
        assert_eq!(photos.bytes_of(&id), Some(image(1, 10)));
        assert!(photos.keep(sign_own(&ada, "ada", 2, Vec::new()).unwrap()));
        assert_eq!((photos.id_of("ada"), photos.bytes_of(&id)), (None, None));
        assert!(!photos.keep(first), "an older photo does not undo a removal");
        let stranger = sign_own(&eve, "eve", 1, image(2, 10)).unwrap();
        assert!(!verified(&ada, &leaves, &stranger), "a device outside the tree is not checked");
    }

    #[test]
    fn the_budget_drops_the_oldest_images_of_other_devices() {
        let ada = engine("ada");
        let mut photos = Photos::default();
        let big = PHOTOS_BUDGET_BYTES / 4 + 1;
        for device in ["me", "first", "second", "third"] {
            photos.keep(sign_own(&ada, device, 1, image(3, big)).unwrap());
        }
        assert_eq!(photos.trim("me"), vec!["first".to_string()]);
        assert!(photos.id_of("me").is_some() && photos.id_of("first").is_none() && photos.id_of("third").is_some());
        photos.retain(&BTreeSet::from(["me", "third"]));
        assert_eq!(photos.held.keys().map(String::as_str).collect::<Vec<_>>(), vec!["me", "third"]);
    }

    #[test]
    fn the_devices_of_a_person_settle_on_one_photo() {
        let (laptop, phone) = (engine("laptop"), engine("phone"));
        let (mut on_laptop, mut on_phone) = (Photos::default(), Photos::default());
        // Both devices change the photo at once, at the same version: the larger device id wins on both.
        let mine = sign_own(&laptop, "laptop", on_laptop.next_version("laptop"), image(1, 10)).unwrap();
        let theirs = sign_own(&phone, "phone", on_phone.next_version("phone"), image(2, 10)).unwrap();
        on_laptop.keep(mine.clone());
        on_phone.keep(theirs.clone());
        assert_eq!(on_phone.take_sibling("phone", &mine), SiblingPhoto::Keep);
        let SiblingPhoto::Adopt(version) = on_laptop.take_sibling("laptop", &theirs) else { panic!("the phone's photo wins") };
        assert_eq!(version, 2);
        let adopted = sign_own(&laptop, "laptop", version, theirs.bytes.clone()).unwrap();
        on_laptop.keep(adopted.clone());
        assert_eq!(on_phone.take_sibling("phone", &adopted), SiblingPhoto::Keep, "the same image ends the exchange");
        assert_eq!(on_phone.next_version("phone"), 3, "the next change counts above the laptop's");
        let removal = sign_own(&phone, "phone", 3, Vec::new()).unwrap();
        assert_eq!(on_laptop.take_sibling("laptop", &removal), SiblingPhoto::Adopt(3));
    }

    #[test]
    fn a_change_made_before_the_echo_of_a_copy_still_wins() {
        let (laptop, phone) = (engine("laptop"), engine("phone"));
        let (mut on_laptop, mut on_phone) = (Photos::default(), Photos::default());
        let first = sign_own(&laptop, "laptop", on_laptop.next_version("laptop"), image(1, 10)).unwrap();
        on_laptop.keep(first.clone());
        let SiblingPhoto::Adopt(version) = on_phone.take_sibling("phone", &first) else { panic!("the phone takes the photo") };
        on_phone.keep(sign_own(&phone, "phone", version, first.bytes.clone()).unwrap());
        // The laptop removes its photo before it reads the phone's copy.
        let removal = sign_own(&laptop, "laptop", on_laptop.next_version("laptop"), Vec::new()).unwrap();
        assert!(matches!(on_phone.take_sibling("phone", &removal), SiblingPhoto::Adopt(_)), "the removal wins over the copy");
    }
}
