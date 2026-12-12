//! Room admins: the MLS admin list, the pseudonymous keys each admin signs its requests to the
//! relay with, and the commits only an admin makes (naming admins, removing members).

use buccanet_protocol::access::access_hash;
use buccanet_protocol::admin_auth::Signed;
use buccanet_protocol::api::{AdminAction, AdminKey};
use buccanet_protocol::crypto;
use buccanet_protocol::envelope::Envelope;
use serde::de::DeserializeOwned;

use crate::client::{Client, Inner};
use crate::commits::PendingCommit;
use crate::error::SdkError;
use crate::events::{ClientEvent, RoomInfo};
use crate::processing::Outcome;
use crate::room_details::SettingsEdit;
use crate::room_state::{OwnAdminKey, RoomState};

fn crypto_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::State(format!("crypto: {error}"))
}

/// A fresh pair of admin keys for one room.
pub fn new_admin_key() -> Result<OwnAdminKey, SdkError> {
    let (key_private, key) = crypto::new_signing_key().map_err(crypto_error)?;
    let (request_private, request_key) = crypto::new_hpke_key().map_err(crypto_error)?;
    Ok(OwnAdminKey { key_private, key, request_private, request_key })
}

/// An admin request for a room, signed with this device's admin key.
fn sign_admin(inner: &Inner, room_id: &str, action: &AdminAction) -> Result<Signed, SdkError> {
    let room = inner.room(room_id)?;
    let key = room.admin_key.as_ref().ok_or_else(|| SdkError::Invalid("only a room admin can do this".into()))?;
    let payload = serde_json::to_string(action).map_err(|error| SdkError::State(error.to_string()))?;
    Signed::new(&key.key_private, &key.key, room_id, room.epoch, payload).map_err(crypto_error)
}

impl Client {
    /// Signs an admin request for a room with this device's admin key, while the state is held.
    pub(crate) async fn signed_request<R: DeserializeOwned>(
        &self,
        inner: &Inner,
        room_id: &str,
        action: AdminAction,
    ) -> Result<R, SdkError> {
        let signed = sign_admin(inner, room_id, &action)?;
        self.relay.admin(room_id, &signed).await
    }

    /// Signs and sends an admin request that changes nothing this device holds. The state is held
    /// only to sign: the relay's answer comes while the device goes on.
    pub(crate) async fn admin_request<R: DeserializeOwned>(&self, room_id: &str, action: AdminAction) -> Result<R, SdkError> {
        let signed = sign_admin(&*self.inner.lock().await, room_id, &action)?;
        self.relay.admin(room_id, &signed).await
    }

    /// Gives this device admin keys for a room it now administers and announces them, so the
    /// other admins register them with the relay.
    pub(crate) async fn announce_admin_keys(&self, room_id: &str) -> Result<(), SdkError> {
        let public = {
            let mut inner = self.inner.lock().await;
            let me = inner.state.identity.device_id.clone();
            let room = inner.room_mut(room_id)?;
            if !room.admin {
                return Ok(());
            }
            let key = match &room.admin_key {
                Some(key) => key.clone(),
                None => {
                    room.admin_key_unregistered = true;
                    new_admin_key()?
                }
            };
            room.admin_key = Some(key.clone());
            room.admin_keys.insert(me, key.public());
            self.persist(&inner);
            key.public()
        };
        self.send_envelope(room_id, &Envelope::AdminKeys(public)).await.map(|_| ())
    }

    /// True once the relay knows this device's admin key. A new admin's key counts once another
    /// admin registered it, which the room's view shows.
    pub(crate) async fn admin_key_registered(&self, room_id: &str) -> Result<bool, SdkError> {
        let (access, key) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            if !room.admin_key_unregistered {
                return Ok(true);
            }
            (room.access(), room.admin_key.as_ref().map(|key| key.key.clone()))
        };
        let view = self.relay.room(room_id, &access).await?;
        let registered = key.is_some_and(|key| view.admins.iter().any(|admin| admin.key == key));
        if registered {
            let mut inner = self.inner.lock().await;
            inner.room_mut(room_id)?.admin_key_unregistered = false;
            self.persist(&inner);
        }
        Ok(registered)
    }

    /// Makes sure this device acts as an admin the relay knows: a device made admin a moment ago
    /// first makes its key, then waits for another admin's device to register it.
    pub(crate) async fn admin_ready(&self, room_id: &str) -> Result<(), SdkError> {
        let (admin, keyed) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            (room.admin, room.admin_key.is_some())
        };
        if !admin {
            return Err(SdkError::Invalid("only a room admin can do this".into()));
        }
        if !keyed {
            // Boxed: announcing sends an envelope, whose path can come back to a settings commit.
            Box::pin(self.announce_admin_keys(room_id)).await?;
        }
        if !self.admin_key_registered(room_id).await? {
            return Err(SdkError::AdminPending);
        }
        Ok(())
    }

    /// Registers another admin's keys with the relay.
    pub(crate) async fn register_admin_key(&self, room_id: &str, key: AdminKey) -> Result<(), SdkError> {
        let _: serde_json::Value = self.admin_request(room_id, AdminAction::AddAdminKey { admin: key }).await?;
        Ok(())
    }

    /// Announces admin keys in the rooms where this device became admin while away.
    pub(crate) async fn catch_up_admin_duties(&self) {
        let owed: Vec<String> = {
            let inner = self.inner.lock().await;
            inner.state.rooms.values().filter(|room| room.admin && room.admin_key.is_none()).map(|room| room.room_id.clone()).collect()
        };
        for room_id in owed {
            if let Err(error) = self.announce_admin_keys(&room_id).await {
                self.host.on_event(ClientEvent::Error { message: format!("admin keys for room {room_id}: {error}") });
            }
        }
    }

    /// Makes a member an admin of a room this device administers, or takes the role back. A
    /// room keeps at least one admin.
    pub async fn set_admin(&self, room_id: &str, device_id: &str, admin: bool) -> Result<RoomInfo, SdkError> {
        let merged = self.retrying(|| self.commit_admins(room_id, device_id, admin)).await?;
        self.deliver(merged).await;
        self.follow_room(room_id).await?;
        self.room(room_id).await
    }

    async fn commit_admins(&self, room_id: &str, device_id: &str, admin: bool) -> Result<Outcome, SdkError> {
        self.admin_ready(room_id).await?;
        let mut inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let group_id = room.group_id.clone();
        let admins = next_admins(room, device_id, admin)?;
        let drop_keys =
            if admin { Vec::new() } else { room.admin_keys.get(device_id).map(|key| vec![key.key.clone()]).unwrap_or_default() };
        let commit = inner.mls.set_control(&group_id, &admins, room.settings())?;
        let next_access_hash = access_hash(&inner.mls.pending_access(&group_id)?);
        let pending = PendingCommit::of(&commit, None);
        self.post_commit(&mut inner, room_id, pending, AdminAction::SetAdmins { commit, next_access_hash, drop_keys }).await
    }

    pub async fn remove_member(&self, room_id: &str, device_id: &str) -> Result<(), SdkError> {
        let merged = self.retrying(|| self.commit_remove(room_id, device_id)).await?;
        self.deliver(merged).await;
        self.follow_room(room_id).await
    }

    /// Removes a member; an admin leaves the admin list in the same commit and its keys the relay.
    async fn commit_remove(&self, room_id: &str, device_id: &str) -> Result<Outcome, SdkError> {
        self.admin_ready(room_id).await?;
        let mut inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        if !room.admin {
            return Err(SdkError::Invalid("only a room admin can remove a member".into()));
        }
        let (group_id, settings) = (room.group_id.clone(), room.settings());
        let admins: Option<Vec<String>> =
            room.is_admin(device_id).then(|| room.admins.iter().filter(|admin| *admin != device_id).cloned().collect());
        let drop_keys = room.admin_keys.get(device_id).map(|key| vec![key.key.clone()]).unwrap_or_default();
        let commit = inner.mls.remove_member(&group_id, device_id, admins.as_deref().map(|admins| (admins, settings)))?;
        let next_access_hash = access_hash(&inner.mls.pending_access(&group_id)?);
        let pending = PendingCommit::of(&commit, None);
        self.post_commit(&mut inner, room_id, pending, AdminAction::Remove { commit, next_access_hash, removed: 1, drop_keys }).await
    }

    /// Writes a room's policy and `listed` into its MLS group, its admins unchanged. The relay
    /// orders the commit as it orders a change of admins.
    pub(crate) async fn commit_settings(&self, room_id: &str, edit: SettingsEdit) -> Result<(), SdkError> {
        self.admin_ready(room_id).await?;
        let merged = self.retrying(|| self.commit_control(room_id, edit)).await?;
        self.deliver(merged).await;
        self.follow_room(room_id).await
    }

    async fn commit_control(&self, room_id: &str, edit: SettingsEdit) -> Result<Outcome, SdkError> {
        let mut inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        if !room.admin {
            return Err(SdkError::Invalid("only a room admin can change its settings".into()));
        }
        let settings = room.settings_to_commit(edit);
        let (group_id, admins) = (room.group_id.clone(), room.admins.clone());
        let commit = inner.mls.set_control(&group_id, &admins, settings)?;
        let next_access_hash = access_hash(&inner.mls.pending_access(&group_id)?);
        let pending = PendingCommit::of(&commit, None);
        let action = AdminAction::SetAdmins { commit, next_access_hash, drop_keys: Vec::new() };
        self.post_commit(&mut inner, room_id, pending, action).await
    }

    /// Writes the settings the rooms this device administers owe their MLS group: rooms made
    /// before the settings moved into the group, and rooms whose agent burst is the former default.
    pub(crate) async fn catch_up_settings(&self) {
        let owed: Vec<String> = {
            let inner = self.inner.lock().await;
            inner.state.rooms.values().filter(|room| room.owes_settings()).map(|room| room.room_id.clone()).collect()
        };
        for room_id in owed {
            if let Err(error) = self.commit_owed_settings(&room_id).await {
                self.host.on_event(ClientEvent::Error { message: format!("settings of room {room_id}: {error}") });
            }
        }
    }

    /// Commits a room's owed settings. Another admin may write them first, which the retry's
    /// sync shows, and then nothing is left to commit.
    async fn commit_owed_settings(&self, room_id: &str) -> Result<(), SdkError> {
        let merged = self
            .retrying(|| async {
                if !self.inner.lock().await.room(room_id)?.owes_settings() {
                    return Ok(Outcome::default());
                }
                self.commit_control(room_id, SettingsEdit::default()).await
            })
            .await?;
        self.deliver(merged).await;
        self.follow_room(room_id).await
    }
}

/// The admin list once `device_id` gains or loses the role.
fn next_admins(room: &RoomState, device_id: &str, admin: bool) -> Result<Vec<String>, SdkError> {
    if !room.admin {
        return Err(SdkError::Invalid("only a room admin can change who administers it".into()));
    }
    let Some(member) = room.member(device_id) else {
        return Err(SdkError::Invalid(format!("{device_id} is not a member of this room")));
    };
    if room.is_admin(device_id) == admin {
        let state = if admin { "already" } else { "not" };
        return Err(SdkError::Invalid(format!("{} is {state} an admin", member.name)));
    }
    let mut admins = room.admins.clone();
    if admin {
        admins.push(device_id.to_string());
    } else {
        admins.retain(|existing| existing != device_id);
    }
    if admins.is_empty() {
        return Err(SdkError::Invalid("a room keeps at least one admin".into()));
    }
    Ok(admins)
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::DeviceKind;

    use super::*;
    use crate::events::MemberInfo;

    fn room(admins: &[&str]) -> RoomState {
        let member = |id: &str| MemberInfo {
            device_id: id.into(),
            name: id.to_uppercase(),
            kind: DeviceKind::Human,
            admin: false,
            person_id: None,
            photo: None,
            silenced: false,
            own: false,
            verified: false,
            invitable: false,
        };
        RoomState {
            admin: admins.contains(&"ada"),
            members: vec![member("ada"), member("bob")],
            admin_id: "ada".into(),
            admins: admins.iter().map(|id| id.to_string()).collect(),
            ..crate::room_state::tests::room()
        }
    }

    #[test]
    fn an_admin_names_and_drops_admins_but_keeps_one() {
        assert_eq!(next_admins(&room(&["ada"]), "bob", true).unwrap(), vec!["ada", "bob"]);
        assert_eq!(next_admins(&room(&["ada", "bob"]), "ada", false).unwrap(), vec!["bob"]);
        assert!(next_admins(&room(&["ada"]), "ada", false).is_err());
        assert!(next_admins(&room(&["ada", "bob"]), "bob", true).is_err());
        assert!(next_admins(&room(&["ada"]), "zed", true).is_err());
        assert!(next_admins(&room(&["bob"]), "ada", true).is_err());
    }
}
