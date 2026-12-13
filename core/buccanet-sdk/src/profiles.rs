//! Member profiles: this device's own, signed and announced in each of its rooms, and other
//! members' profiles, kept once their signature checks against the signing key of the device's
//! leaf in the room's MLS tree. Names then come from inside the rooms, never from the relay.

use std::collections::BTreeMap;

use buccanet_protocol::envelope::Envelope;
use buccanet_protocol::profile::Profile;

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::mls::{Leaf, MlsEngine};
use crate::state::Identity;

/// Device id to the newest checked profile of that device.
pub type Profiles = BTreeMap<String, Profile>;

/// Profiles per envelope when an admin passes every member's on, so each envelope stays far
/// below the relay's message size bound.
const PROFILES_PER_SHARE: usize = 100;

/// This device's profile at `version`, signed with its MLS signing key.
pub fn sign_own(mls: &MlsEngine, identity: &Identity, version: u64) -> Result<Profile, SdkError> {
    let content = Profile::signed_bytes(&identity.device_id, &identity.name, identity.kind, version);
    Ok(Profile {
        device_id: identity.device_id.clone(),
        name: identity.name.clone(),
        kind: identity.kind,
        version,
        signature: mls.sign(&content)?,
    })
}

/// Keeps each profile signed by the key of its device's leaf in `leaves` and newer than the one
/// held. Returns true when one was kept.
pub fn adopt(mls: &MlsEngine, held: &mut Profiles, leaves: &[Leaf], incoming: Vec<Profile>) -> bool {
    let mut kept = false;
    for profile in incoming {
        let Some(leaf) = leaves.iter().find(|leaf| leaf.device_id == profile.device_id) else { continue };
        if held.get(&profile.device_id).is_some_and(|known| known.version >= profile.version) {
            continue;
        }
        if !mls.verify(&profile.content(), &leaf.signature_key, &profile.signature) {
            continue;
        }
        held.insert(profile.device_id.clone(), profile);
        kept = true;
    }
    kept
}

impl Inner {
    /// Signs this device's first profile, for a device registered before profiles existed.
    pub(crate) fn ensure_own_profile(&mut self) -> Result<(), SdkError> {
        if self.state.profiles.contains_key(&self.state.identity.device_id) {
            return Ok(());
        }
        let profile = sign_own(&self.mls, &self.state.identity, 1)?;
        self.state.profiles.insert(profile.device_id.clone(), profile);
        Ok(())
    }

    fn own_profile(&self) -> Result<Profile, SdkError> {
        self.state
            .profiles
            .get(&self.state.identity.device_id)
            .cloned()
            .ok_or_else(|| SdkError::State("this device has no signed profile".into()))
    }
}

impl Client {
    /// Announces this device's profile in a room, once per version.
    pub(crate) async fn announce_profile(&self, room_id: &str) -> Result<(), SdkError> {
        let own = self.inner.lock().await.own_profile()?;
        self.send_envelope(room_id, &Envelope::Profiles(vec![own.clone()])).await?;
        let mut inner = self.inner.lock().await;
        inner.room_mut(room_id)?.announced = own.version;
        self.persist(&inner);
        Ok(())
    }

    /// Announces this device's profile in every room that has not seen its current version,
    /// such as rooms joined before profiles existed.
    pub(crate) async fn announce_profiles(&self) {
        let unannounced: Vec<String> = {
            let inner = self.inner.lock().await;
            let Ok(own) = inner.own_profile() else { return };
            inner.state.rooms.values().filter(|room| room.announced < own.version).map(|room| room.room_id.clone()).collect()
        };
        for room_id in unannounced {
            if let Err(error) = self.announce_profile(&room_id).await {
                tracing::warn!("profile for room {room_id}: {error}");
            }
        }
    }

    /// Passes every member's profile on, for a member the admin just let in.
    pub(crate) async fn share_profiles(&self, room_id: &str) -> Result<(), SdkError> {
        let profiles: Vec<Profile> = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            // A profile whose name the protocol refuses would make members refuse the whole share,
            // and every member let in later would see no one's name: it stays out.
            let held = room.members.iter().filter_map(|member| inner.state.profiles.get(&member.device_id).cloned());
            held.filter(|profile| Profile::name_fits(&profile.name)).collect()
        };
        for chunk in profiles.chunks(PROFILES_PER_SHARE) {
            self.send_envelope(room_id, &Envelope::Profiles(chunk.to_vec())).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buccanet_protocol::api::DeviceKind;

    fn device(id: &str, name: &str) -> (MlsEngine, Identity) {
        let mls = MlsEngine::new(id, MlsEngine::new_signer().unwrap()).unwrap();
        let identity = Identity {
            device_id: id.into(),
            token: String::new(),
            name: name.into(),
            kind: DeviceKind::Agent,
            relay_url: String::new(),
            public_key: mls.public_key(),
        };
        (mls, identity)
    }

    #[test]
    fn keeps_profiles_signed_by_the_leaf_key_and_newer_than_held() {
        let (ada, ada_id) = device("ada", "Ada");
        let (eve, _) = device("eve", "Eve");
        let leaves = [Leaf { device_id: "ada".into(), signature_key: ada.public_key() }];
        let mut held = Profiles::new();

        let forged = sign_own(&eve, &ada_id, 5).unwrap();
        assert!(!adopt(&ada, &mut held, &leaves, vec![forged]));

        let first = sign_own(&ada, &ada_id, 1).unwrap();
        assert!(adopt(&eve, &mut held, &leaves, vec![first.clone()]));
        assert!(!adopt(&eve, &mut held, &leaves, vec![first]));

        let renamed = sign_own(&ada, &Identity { name: "Ada Lovelace".into(), ..ada_id.clone() }, 2).unwrap();
        let tampered = Profile { name: "Mallory".into(), ..renamed.clone() };
        assert!(!adopt(&eve, &mut held, &leaves, vec![tampered]));
        assert!(adopt(&eve, &mut held, &leaves, vec![renamed]));
        assert_eq!(held["ada"].name, "Ada Lovelace");

        let stranger = sign_own(&eve, &Identity { device_id: "eve".into(), ..ada_id }, 1).unwrap();
        assert!(!adopt(&ada, &mut held, &leaves, vec![stranger]));
    }
}
