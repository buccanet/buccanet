//! Creating rooms, their title and rules, leaving, and what the relay says of a room.

use std::collections::BTreeMap;
use std::future::Future;

use buccanet_credentials::context;
use buccanet_protocol::access::access_hash;
use buccanet_protocol::api::{CreateRoom, RoomPolicy};
use buccanet_protocol::control::RoomSettings;
use buccanet_protocol::crypto::random;
use buccanet_protocol::envelope::Envelope;
use buccanet_protocol::kind::RoomKind;
use rand::RngCore;

use crate::admins::new_admin_key;
use crate::client::Client;
use crate::error::SdkError;
use crate::events::{ClientEvent, RoomInfo};
use crate::history::build_share;
use crate::processing::reconcile;
use crate::room_details::SettingsEdit;
use crate::room_state::{OwnAdminKey, RoomState};
use crate::rules;
use crate::time::now_secs;

const COMMIT_ATTEMPTS: usize = 3;

impl Client {
    /// Creates a room. The relay learns its group id, its policy, the creator's pseudonymous
    /// admin key and the hash of the first epoch's token: nothing that names the creator. The
    /// policy also goes into the MLS group, where members read it.
    pub async fn create_room(&self, title: Option<String>, policy: RoomPolicy) -> Result<RoomInfo, SdkError> {
        self.create_room_as(title, policy, None).await
    }

    /// Creates a room, of `kind` when it is a direct chat or a person's devices: those get no
    /// default rules, so they open as quietly as a group does.
    pub(crate) async fn create_room_as(
        &self,
        title: Option<String>,
        policy: RoomPolicy,
        kind: Option<RoomKind>,
    ) -> Result<RoomInfo, SdkError> {
        self.ready().await?;
        let limit = self.inner.lock().await.relay_keys()?.limits.create;
        let presentation = self.present(&context::create(now_secs() / 86_400), limit, 1).await?.remove(0);
        let info = self.register_room(title.clone(), policy, kind.as_ref(), presentation).await?;
        self.follow_room(&info.room_id).await?;
        if let Some(title) = &title {
            self.send_envelope(&info.room_id, &Envelope::RoomMeta { title: title.clone(), description: None }).await?;
        }
        self.announce_profile(&info.room_id).await?;
        self.announce_card(&info.room_id).await?;
        self.announce_admin_keys(&info.room_id).await?;
        if let Err(error) = self.upkeep_wakes().await {
            tracing::warn!("wakes: {error}");
        }
        if kind.is_some() {
            return self.room(&info.room_id).await;
        }
        self.set_room_rules(&info.room_id, &rules::default_rules(title.as_deref()).text).await
    }

    /// Makes the MLS group and registers the room with the relay.
    async fn register_room(
        &self,
        title: Option<String>,
        policy: RoomPolicy,
        kind: Option<&RoomKind>,
        presentation: Vec<u8>,
    ) -> Result<RoomInfo, SdkError> {
        let mut group_id = vec![0u8; 16];
        rand::thread_rng().fill_bytes(&mut group_id);
        let mut inner = self.inner.lock().await;
        inner.mls.create_group(&group_id, RoomSettings::new(policy, false), kind)?;
        let (access, key) = (inner.mls.access(&group_id)?, new_admin_key()?);
        let body = CreateRoom { group_id: group_id.clone(), policy, admin: key.public(), access_hash: access_hash(&access), presentation };
        let created = self.relay.create_room(&body).await?;
        let room = created_room(NewRoom {
            room_id: created.room_id.clone(),
            group_id,
            title,
            policy,
            access,
            key,
            me: inner.state.identity.device_id.clone(),
            post_limit: inner.relay_keys()?.limits.post,
        })?;
        inner.state.rooms.insert(created.room_id.clone(), room);
        reconcile(&mut inner, &created.room_id);
        self.persist(&inner);
        inner.room(&created.room_id).map(|room| room.info())
    }

    /// Gives the default rules to the rooms this device administers that have none.
    pub(crate) async fn adopt_default_rules(&self) {
        let missing: Vec<(String, Option<String>)> = {
            let inner = self.inner.lock().await;
            inner
                .state
                .rooms
                .values()
                .filter(|room| room.admin && room.rules.is_none() && room.kind.is_none())
                .map(|room| (room.room_id.clone(), room.title.clone()))
                .collect()
        };
        for (room_id, title) in missing {
            if let Err(error) = self.set_room_rules(&room_id, &rules::default_rules(title.as_deref()).text).await {
                self.host.on_event(ClientEvent::Error { message: format!("default rules for room {room_id}: {error}") });
            }
        }
    }

    /// Replaces the rules of a room this device administers; every member receives them.
    pub async fn set_room_rules(&self, room_id: &str, text: &str) -> Result<RoomInfo, SdkError> {
        let text = text.trim().to_string();
        if text.is_empty() {
            return Err(SdkError::Invalid("room rules need some text".into()));
        }
        let rules = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            if !room.admin {
                return Err(SdkError::Invalid("only a room admin can change its rules".into()));
            }
            rules::next(room.rules.as_ref(), text)
        };
        self.send_envelope(room_id, &Envelope::RoomRules(rules.clone())).await?;
        self.updated(room_id, |room| room.rules = Some(rules)).await
    }

    /// Renames a room this device administers. Members take a title from a room admin only.
    pub async fn rename_room(&self, room_id: &str, title: &str) -> Result<RoomInfo, SdkError> {
        let title = title.trim().to_string();
        if title.is_empty() {
            return Err(SdkError::Invalid("a room needs a title".into()));
        }
        let (admin, description) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            (room.admin, room.details.description.clone())
        };
        if !admin {
            return Err(SdkError::Invalid("only a room admin can rename it".into()));
        }
        self.post_room_meta(room_id, Envelope::RoomMeta { title, description }).await
    }

    /// Applies a change this device made to a room and tells the host.
    async fn updated(&self, room_id: &str, change: impl FnOnce(&mut RoomState)) -> Result<RoomInfo, SdkError> {
        let info = {
            let mut inner = self.inner.lock().await;
            change(inner.room_mut(room_id)?);
            let info = inner.room(room_id)?.info();
            self.persist(&inner);
            info
        };
        self.host.on_event(ClientEvent::RoomUpdated { room: info.clone() });
        Ok(info)
    }

    /// Leaves a room: the members learn it from a sealed message, a room admin removes this
    /// device from the group, and this device forgets the room and its keys at once. A direct
    /// chat is left as `leave_direct` says, and a group this device is alone in is closed. The
    /// last admin of a group with other members cannot leave.
    pub async fn leave_room(&self, room_id: &str) -> Result<(), SdkError> {
        let (direct, alone, last_admin) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let group = room.kind.is_none();
            (room.peer.is_some(), group && room.members.len() <= 1, room.admin && room.admins.len() == 1)
        };
        if direct {
            return self.leave_direct(room_id).await;
        }
        if alone {
            return self.close_room(room_id).await;
        }
        if last_admin {
            return Err(SdkError::LastAdmin);
        }
        self.announce_leaving(room_id).await
    }

    /// Closes a room nobody else is in: the requests still waiting are turned down and its links
    /// revoked, so nobody waits on a room that no longer answers, then it is forgotten.
    async fn close_room(&self, room_id: &str) -> Result<(), SdkError> {
        let waiting: Vec<String> =
            self.inner.lock().await.room(room_id)?.pending.iter().map(|request| request.request_id.clone()).collect();
        for request_id in waiting {
            if let Err(error) = self.reject(room_id, &request_id).await {
                tracing::warn!("turning down a request of room {room_id}: {error}");
            }
        }
        self.revoke_all_invites(room_id).await;
        self.forget_room(room_id).await
    }

    /// Tells the members this device leaves, then forgets the room.
    pub(crate) async fn announce_leaving(&self, room_id: &str) -> Result<(), SdkError> {
        self.send_envelope(room_id, &Envelope::Leaving).await?;
        self.forget_room(room_id).await
    }

    /// Drops a room from this device alone: its keys, messages and members go. It serves a
    /// device that stops tending a room it is the only admin of, and so cannot leave, such as the
    /// admission service of a public room after it moves its listing.
    pub async fn forget_room(&self, room_id: &str) -> Result<(), SdkError> {
        let mut inner = self.inner.lock().await;
        let room = inner.state.rooms.remove(room_id).ok_or_else(|| SdkError::UnknownRoom(room_id.into()))?;
        inner.mls.delete_group(&room.group_id)?;
        inner.forget_departed();
        self.persist(&inner);
        drop(inner);
        self.host.on_event(room.left_event());
        Ok(())
    }

    /// Runs a commit again, after a sync, while another admin moved the room to a newer epoch.
    pub(crate) async fn retrying<T, F, Fut>(&self, mut commit: F) -> Result<T, SdkError>
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = Result<T, SdkError>>,
    {
        let mut attempt = 1;
        loop {
            match commit().await {
                Err(error) if error.is_stale_epoch() && attempt < COMMIT_ATTEMPTS => {
                    attempt += 1;
                    self.sync().await?;
                }
                // The relay may have ordered the commit before its answer was lost: the room's log
                // tells, and the sync merges or drops it.
                Err(error @ SdkError::Network(_)) => {
                    if let Err(unread) = self.sync().await {
                        tracing::warn!("sync after a commit without answer: {unread}");
                    }
                    return Err(error);
                }
                other => return other,
            }
        }
    }

    pub(crate) async fn share_history(&self, room_id: &str) -> Result<(), SdkError> {
        let share = {
            let inner = self.inner.lock().await;
            build_share(inner.room(room_id)?, inner.me())
        };
        match share {
            Some(envelope) => self.send_envelope(room_id, &envelope).await.map(|_| ()),
            None => Ok(()),
        }
    }

    /// Reloads what the relay says of a room: its pace, and its policy and listing while its
    /// admins have not written them into the MLS group. Who is in it stays what the MLS tree
    /// says. An admin whose room the relay stopped listing, as when its slug moved to another
    /// room, writes the end of the listing into the group: the one change it takes from the relay.
    pub async fn refresh_room(&self, room_id: &str) -> Result<RoomInfo, SdkError> {
        let access = self.inner.lock().await.access(room_id)?;
        let view = self.relay.room(room_id, &access).await?;
        let (info, unlisted, behind) = {
            let mut inner = self.inner.lock().await;
            let room = inner.room_mut(room_id)?;
            if room.group_id != view.group_id {
                return Err(SdkError::Invalid(format!("the relay maps room {room_id} to another MLS group")));
            }
            let unlisted = room.settings_in_group && room.admin && room.listed && !view.listed;
            let behind = (room.settings_in_group && room.admin && view.policy != room.policy).then_some(room.policy);
            if !room.settings_in_group {
                if !room.admin {
                    room.policy = view.policy;
                }
                room.listed = view.listed;
            }
            room.post_limit = view.post_limit;
            reconcile(&mut inner, room_id);
            let info = inner.room(room_id)?.info();
            self.persist(&inner);
            (info, unlisted, behind)
        };
        // The relay's copy of the policy follows the group's, which an earlier change may not have reached.
        if let Some(policy) = behind
            && let Err(error) = self.share_policy(room_id, policy).await
        {
            tracing::warn!("policy of room {room_id}: {error}");
        }
        if unlisted {
            self.commit_settings(room_id, SettingsEdit { listed: Some(false), ..SettingsEdit::default() }).await?;
            return self.room(room_id).await;
        }
        self.host.on_event(ClientEvent::RoomUpdated { room: info.clone() });
        Ok(info)
    }
}

/// What a device knows of a room it just created.
struct NewRoom {
    room_id: String,
    group_id: Vec<u8>,
    title: Option<String>,
    policy: RoomPolicy,
    access: Vec<u8>,
    key: OwnAdminKey,
    me: String,
    post_limit: u32,
}

fn created_room(new: NewRoom) -> Result<RoomState, SdkError> {
    Ok(RoomState {
        room_id: new.room_id,
        group_id: new.group_id,
        title: new.title,
        policy: new.policy,
        admin: true,
        start_seq: 1,
        access: new.access,
        member_secret: random(32).map_err(|error| SdkError::State(error.to_string()))?,
        history_imported: true,
        settings_in_group: true,
        post_limit: new.post_limit,
        admin_id: new.me.clone(),
        admins: vec![new.me.clone()],
        admin_keys: BTreeMap::from([(new.me, new.key.public())]),
        admin_key: Some(new.key),
        activity_ms: crate::time::now_ms(),
        ..RoomState::default()
    })
}
