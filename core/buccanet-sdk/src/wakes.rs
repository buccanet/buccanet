//! Wake handles: once its app gives a push token, the device leaves a handle with the relay for
//! each room that may notify, and one for the person's mailbox, each sealed to the push gateway
//! (`buccanet_protocol::wake`). The handles follow the rooms: a room joined gets one, a room left
//! or set to off loses it, and each is registered again once a day so the relay keeps it.

use std::collections::BTreeMap;

use buccanet_protocol::api::features;
use buccanet_protocol::crypto::{random, sha256};
use buccanet_protocol::wake::{
    self, DeleteWake, HANDLE_ID_BYTES, MIN_INTERVAL_SECS, NotificationLevel, Platform, PushTarget, RegisterMailboxWake, RegisterRoomWake,
    SECRET_BYTES, WakeHandle,
};
use serde::{Deserialize, Serialize};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::time::now_secs;

/// The spot of the person's mailbox among the room ids.
const MAILBOX: &str = "mailbox";

fn crypto_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::State(format!("crypto: {error}"))
}

/// A handle this device left with the relay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnWake {
    #[serde(with = "buccanet_protocol::b64")]
    pub handle_id: Vec<u8>,
    #[serde(with = "buccanet_protocol::b64")]
    pub secret: Vec<u8>,
    pub interval: u32,
}

/// Where this device receives pushes, and the handles it left: one per room id, and `MAILBOX`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wakes {
    #[serde(default)]
    pub target: Option<PushTarget>,
    /// The gateway key the handles are sealed to; set once the relay announced it.
    #[serde(default, with = "buccanet_protocol::b64::option")]
    pub key: Option<Vec<u8>>,
    #[serde(default)]
    pub handles: BTreeMap<String, OwnWake>,
    /// The day, counted from the Unix epoch, the handles were last registered again.
    #[serde(default)]
    pub refreshed_day: u64,
}

/// What the handles have to become: the spots to register with their interval, and the handles
/// to take back.
#[derive(Debug, Default, PartialEq)]
struct WakePlan {
    register: Vec<(String, u32)>,
    delete: Vec<(String, OwnWake)>,
}

/// Compares the handles held with the spots that should wake. `renew` registers every spot again.
fn plan(held: &BTreeMap<String, OwnWake>, wanted: &BTreeMap<String, u32>, renew: bool) -> WakePlan {
    let register = wanted
        .iter()
        .filter(|(spot, interval)| renew || held.get(*spot).is_none_or(|own| own.interval != **interval))
        .map(|(spot, interval)| (spot.clone(), *interval))
        .collect();
    let delete = held.iter().filter(|(spot, _)| !wanted.contains_key(*spot)).map(|(spot, own)| (spot.clone(), own.clone())).collect();
    WakePlan { register, delete }
}

impl Inner {
    /// The spots that wake this device: each room not set to off, and the mailbox once it has one.
    fn wanted_wakes(&self) -> BTreeMap<String, u32> {
        let rooms =
            self.state.rooms.values().filter_map(|room| room.notifications.interval().map(|interval| (room.room_id.clone(), interval)));
        let mailbox = self.mailbox_watch().map(|_| (MAILBOX.to_string(), MIN_INTERVAL_SECS));
        rooms.chain(mailbox).collect()
    }

    /// The held handle of a spot sealed again, so the relay replaces it, or a fresh one.
    fn wake_handle(&self, spot: &str, key: &[u8], interval: u32) -> Result<(WakeHandle, OwnWake), SdkError> {
        let own = match self.state.wakes.handles.get(spot) {
            Some(held) => OwnWake { interval, ..held.clone() },
            None => fresh_wake(interval)?,
        };
        Ok((self.sealed_handle(key, &own)?, own))
    }

    /// A handle as the relay takes it: the push target sealed to the gateway, and the secret's hash.
    fn sealed_handle(&self, key: &[u8], own: &OwnWake) -> Result<WakeHandle, SdkError> {
        let target = self.state.wakes.target.as_ref().ok_or_else(|| SdkError::State("this device has no push token".into()))?;
        let sealed = wake::seal(key, target).map_err(crypto_error)?;
        Ok(WakeHandle { handle_id: own.handle_id.clone(), sealed, secret_hash: sha256(&own.secret), interval: own.interval })
    }
}

fn fresh_wake(interval: u32) -> Result<OwnWake, SdkError> {
    Ok(OwnWake { handle_id: random(HANDLE_ID_BYTES).map_err(crypto_error)?, secret: random(SECRET_BYTES).map_err(crypto_error)?, interval })
}

impl Client {
    /// Takes the push token the app received from Firebase or Apple, and leaves the handles that
    /// let the relay wake this device. A new token seals every handle again.
    pub async fn set_push_token(&self, platform: Platform, token: String) -> Result<(), SdkError> {
        {
            let mut inner = self.inner.lock().await;
            let target = PushTarget { platform, token };
            if inner.state.wakes.target.as_ref() != Some(&target) {
                inner.state.wakes.target = Some(target);
                inner.state.wakes.refreshed_day = 0;
                self.persist(&inner);
            }
        }
        self.upkeep_wakes().await
    }

    /// Takes every handle back: the relay no longer wakes this device.
    pub async fn clear_push_token(&self) -> Result<(), SdkError> {
        let _upkeep = self.wakes_lock.lock().await;
        let handles = {
            let mut inner = self.inner.lock().await;
            inner.state.wakes.target = None;
            let handles = std::mem::take(&mut inner.state.wakes.handles);
            self.persist(&inner);
            handles
        };
        for own in handles.into_values() {
            self.relay.delete_wake(&DeleteWake { handle_id: own.handle_id, secret: own.secret }).await?;
        }
        Ok(())
    }

    /// Sets how often a room wakes this device and notifies the person.
    pub async fn set_room_notifications(&self, room_id: &str, level: NotificationLevel) -> Result<(), SdkError> {
        let info = {
            let mut inner = self.inner.lock().await;
            let room = inner.room_mut(room_id)?;
            room.notifications = level;
            let info = room.info();
            self.persist(&inner);
            info
        };
        self.host.on_event(ClientEvent::RoomUpdated { room: info });
        self.upkeep_wakes().await
    }

    /// Brings the handles in line with the rooms: registers the missing ones, takes back the ones
    /// of rooms left or set to off, and once a day registers them all again. A relay without
    /// wakes, or a device without a push token, leaves nothing.
    pub(crate) async fn upkeep_wakes(&self) -> Result<(), SdkError> {
        let _upkeep = self.wakes_lock.lock().await;
        if self.inner.lock().await.state.wakes.target.is_none() {
            return Ok(());
        }
        let Some(key) = self.wake_key().await? else { return Ok(()) };
        let today = now_secs() / 86_400;
        let (wanted, todo) = {
            let mut inner = self.inner.lock().await;
            let renew = inner.state.wakes.refreshed_day < today || inner.state.wakes.key.as_ref() != Some(&key);
            inner.state.wakes.key = Some(key.clone());
            let wanted = inner.wanted_wakes();
            (wanted.clone(), plan(&inner.state.wakes.handles, &wanted, renew))
        };
        for (spot, own) in todo.delete {
            self.relay.delete_wake(&DeleteWake { handle_id: own.handle_id, secret: own.secret }).await?;
            self.forget_wake(&spot).await;
        }
        let mut complete = true;
        for (spot, interval) in todo.register {
            if let Err(error) = self.register_wake(&spot, &key, interval).await {
                tracing::warn!("wake for {spot}: {error}");
                complete = false;
            }
        }
        let mut inner = self.inner.lock().await;
        if complete && wanted.keys().all(|spot| inner.state.wakes.handles.contains_key(spot)) {
            inner.state.wakes.refreshed_day = today;
        }
        self.persist(&inner);
        Ok(())
    }

    /// Leaves one handle with the relay, under the room's current access or the mailbox secret.
    async fn register_wake(&self, spot: &str, key: &[u8], interval: u32) -> Result<(), SdkError> {
        let (handle, own, mailbox, access) = {
            let inner = self.inner.lock().await;
            let (handle, own) = inner.wake_handle(spot, key, interval)?;
            let mailbox = (spot == MAILBOX).then(|| inner.mailbox_watch()).flatten();
            let access = inner.state.rooms.get(spot).map(|room| room.access());
            (handle, own, mailbox, access)
        };
        match (mailbox, access) {
            (Some(mailbox), _) => self.relay.register_mailbox_wake(&RegisterMailboxWake { mailbox, handle }).await?,
            (None, Some(access)) => self.relay.register_room_wake(&RegisterRoomWake { room_id: spot.into(), access, handle }).await?,
            (None, None) => return Ok(()),
        }
        let mut inner = self.inner.lock().await;
        inner.state.wakes.handles.insert(spot.into(), own);
        self.persist(&inner);
        Ok(())
    }

    /// The push gateway's key, when the relay wakes devices.
    async fn wake_key(&self) -> Result<Option<Vec<u8>>, SdkError> {
        let info = self.relay.info().await?;
        Ok(info.wake_key.filter(|_| info.features.iter().any(|feature| feature == features::WAKES)))
    }

    async fn forget_wake(&self, spot: &str) {
        let mut inner = self.inner.lock().await;
        inner.state.wakes.handles.remove(spot);
        self.persist(&inner);
    }

    /// A handle for a join request, which wakes this device once an admin answers. The relay
    /// deletes it with the request, so the device keeps nothing of it.
    pub(crate) async fn request_wake(&self) -> Option<WakeHandle> {
        self.inner.lock().await.state.wakes.target.as_ref()?;
        let key = match self.wake_key().await {
            Ok(key) => key?,
            Err(error) => {
                tracing::warn!("the join request goes without a wake: {error}");
                return None;
            }
        };
        let inner = self.inner.lock().await;
        fresh_wake(MIN_INTERVAL_SECS).and_then(|own| inner.sealed_handle(&key, &own)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(interval: u32) -> OwnWake {
        OwnWake { handle_id: vec![1], secret: vec![2], interval }
    }

    #[test]
    fn the_plan_registers_what_is_missing_or_changed_and_takes_back_what_no_longer_wakes() {
        let held = BTreeMap::from([("a".to_string(), own(30)), ("b".to_string(), own(30)), ("gone".to_string(), own(30))]);
        let wanted = BTreeMap::from([("a".to_string(), 30), ("b".to_string(), 600), ("new".to_string(), 30)]);
        let todo = plan(&held, &wanted, false);
        assert_eq!(todo.register, vec![("b".to_string(), 600), ("new".to_string(), 30)]);
        assert_eq!(todo.delete, vec![("gone".to_string(), own(30))]);
        assert_eq!(plan(&held, &wanted, true).register.len(), 3, "a renewal registers every spot again");
    }
}
