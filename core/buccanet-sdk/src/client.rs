//! The device: state, persistence and identity. Following rooms lives in `sync.rs` and
//! `streaming.rs`; room operations in `rooms.rs`, `joining.rs`, `requests.rs` and `messaging.rs`.

use std::collections::BTreeSet;
use std::sync::Arc;

use buccanet_protocol::api::{Access, DeviceKind, RegisterDevice};
use buccanet_protocol::envelope::Author;
use futures::lock::Mutex;

use crate::error::SdkError;
use crate::events::{ChatMessage, ClientEvent, RoomInfo};
use crate::live::Live;
use crate::mls::{Leaf, MlsEngine};
use crate::relay::{RelayClient, check_relay_url};
use crate::room_state::RoomState;
use crate::state::{Decoded, Identity, Owner, Persisted, RelayKeys, Upgraded};
use crate::trust::{pin_new, prune};

/// Implemented by the app that embeds the SDK.
pub trait ClientHost: Send + Sync {
    fn on_event(&self, event: ClientEvent);
    /// Called after every change; store the blob where the platform keeps secrets.
    fn save_state(&self, state: Vec<u8>);
}

pub struct Inner {
    pub state: Persisted,
    pub mls: MlsEngine,
    /// The live stream open on the relay, to which new rooms and epochs are added.
    pub stream_id: Option<String>,
    /// The device was deleted (`deletion.rs`): nothing is saved any more.
    pub deleted: bool,
}

impl Inner {
    pub fn me(&self) -> Author {
        Author { name: self.state.identity.name.clone(), kind: self.state.identity.kind }
    }

    pub fn room(&self, room_id: &str) -> Result<&RoomState, SdkError> {
        self.state.rooms.get(room_id).ok_or_else(|| SdkError::UnknownRoom(room_id.into()))
    }

    pub fn room_mut(&mut self, room_id: &str) -> Result<&mut RoomState, SdkError> {
        self.state.rooms.get_mut(room_id).ok_or_else(|| SdkError::UnknownRoom(room_id.into()))
    }

    /// The access token of a room's current epoch, as the relay takes it.
    pub fn access(&self, room_id: &str) -> Result<Access, SdkError> {
        Ok(self.room(room_id)?.access())
    }

    /// Reads each room's admins from its MLS group and pins every device in its tree.
    fn adopt_trees(&mut self) -> Result<(), SdkError> {
        let me = self.state.identity.device_id.clone();
        for room in self.state.rooms.values_mut() {
            let leaves = self.mls.members(&room.group_id)?;
            room.adopt_control(self.mls.control(&room.group_id)?, &me);
            pin_new(&mut self.state.pins, &leaves);
        }
        self.forget_departed();
        Ok(())
    }

    /// Drops the pinned keys, profiles and photos of devices that share no room with this device any
    /// more, and the cards of people met no more. The keys of contacts' devices stay pinned.
    pub fn forget_departed(&mut self) {
        self.forget_strangers();
        let state = &mut self.state;
        let contact_devices: Vec<String> = state
            .contacts
            .entries
            .values()
            .filter(|entry| !entry.removed)
            .filter_map(|entry| buccanet_protocol::person::verify_chain(&entry.card.chain).ok())
            .flat_map(|roster| roster.devices.into_iter().map(|device| device.device_id))
            .collect();
        let members = state.rooms.values().flat_map(|room| room.members.iter().map(|member| member.device_id.as_str()));
        let present: BTreeSet<&str> =
            members.chain([state.identity.device_id.as_str()]).chain(contact_devices.iter().map(String::as_str)).collect();
        prune(&mut state.pins, &present);
        state.profiles.retain(|device_id, _| present.contains(device_id.as_str()));
        state.photos.retain(&present);
    }
}

#[derive(Clone)]
pub struct Client {
    pub(crate) inner: Arc<Mutex<Inner>>,
    /// What the device holds while online: signal keys and counters, presence, activity.
    pub(crate) live: Arc<std::sync::Mutex<Live>>,
    pub(crate) relay: RelayClient,
    pub(crate) host: Arc<dyn ClientHost>,
    identity: Arc<Identity>,
    /// Held while the wake handles change, so two upkeeps never register and take back at once.
    pub(crate) wakes_lock: Arc<Mutex<()>>,
    /// Held while outbox messages go out, so they leave once each and in order.
    pub(crate) outbox_lock: Arc<Mutex<()>>,
    /// Where the bytes of attachments live on this device, once the app set it.
    pub(crate) media: Arc<std::sync::RwLock<Option<Arc<dyn crate::media_store::MediaStore>>>>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JoinPending {
    pub room_id: String,
    pub request_id: String,
    /// The room's name as the invitation gave it, when it named one.
    #[serde(default)]
    pub title: Option<String>,
}

impl JoinPending {
    pub(crate) fn of(own: &crate::state::OwnRequest) -> Self {
        Self { room_id: own.room_id.clone(), request_id: own.request_id.clone(), title: own.title.clone() }
    }
}

impl Client {
    /// Creates a new device on the relay. Its keys never leave this process; the relay learns
    /// its signing key, never its name or kind.
    pub async fn register(relay_url: &str, name: &str, kind: DeviceKind, host: Arc<dyn ClientHost>) -> Result<Self, SdkError> {
        check_relay_url(relay_url)?;
        if !buccanet_protocol::profile::Profile::name_fits(name) {
            return Err(SdkError::Invalid("a name has 1 to 60 characters".into()));
        }
        let anonymous = RelayClient::new(relay_url, None);
        let info = anonymous.info().await?;
        let signer = MlsEngine::new_signer()?;
        let registered = anonymous.register(&RegisterDevice { public_key: signer.public().to_vec() }).await?;
        registered
            .certificate
            .check(&info.certificate_key)
            .map_err(|_| SdkError::State("the relay's certificate does not check out".into()))?;
        let mls = MlsEngine::new(&registered.device_id, signer)?;
        let identity = Identity {
            device_id: registered.device_id,
            token: registered.token,
            name: name.to_string(),
            kind,
            relay_url: relay_url.trim_end_matches('/').to_string(),
            public_key: mls.public_key(),
        };
        let mut state = Persisted::new(identity);
        state.relay = Some(RelayKeys { certificate_key: info.certificate_key, credential_key: info.credential_key, limits: info.limits });
        state.certificate = Some(registered.certificate);
        pin_new(&mut state.pins, &[Leaf { device_id: state.identity.device_id.clone(), signature_key: mls.public_key() }]);
        let mut inner = Inner { state, mls, stream_id: None, deleted: false };
        inner.ensure_own_profile()?;
        inner.ensure_person()?;
        let client = Self::assemble(inner, host);
        client.persist(&*client.inner.lock().await);
        Ok(client)
    }

    /// Reopens a device from the blob last given to [`ClientHost::save_state`].
    pub fn restore(state: &[u8], host: Arc<dyn ClientHost>) -> Result<Self, SdkError> {
        let mut inner = match Persisted::decode(state)? {
            Decoded::Current(persisted, snapshot) => {
                check_relay_url(&persisted.identity.relay_url)?;
                let mls = MlsEngine::restore(&persisted.identity.device_id, &persisted.identity.public_key, snapshot)?;
                let mut inner = Inner { state: *persisted, mls, stream_id: None, deleted: false };
                inner.adopt_trees()?;
                inner
            }
            Decoded::Upgraded(upgraded) => upgraded_inner(upgraded)?,
        };
        inner.ensure_own_profile()?;
        inner.ensure_person()?;
        let client = Self::assemble(inner, host);
        Ok(client)
    }

    fn assemble(inner: Inner, host: Arc<dyn ClientHost>) -> Self {
        let identity = Arc::new(inner.state.identity.clone());
        let relay = RelayClient::new(&identity.relay_url, Some(identity.token.clone()));
        Self {
            inner: Arc::new(Mutex::new(inner)),
            live: Arc::default(),
            relay,
            host,
            identity,
            wakes_lock: Arc::default(),
            outbox_lock: Arc::default(),
            media: Arc::default(),
        }
    }

    /// Pins the relay's keys and takes the device's certificate, for a device that has neither,
    /// such as one saved by an earlier Buccanet.
    pub(crate) async fn ready(&self) -> Result<(), SdkError> {
        let (keys, certificate) = {
            let inner = self.inner.lock().await;
            (inner.state.relay.is_some(), inner.state.certificate.is_some())
        };
        if keys && certificate {
            return Ok(());
        }
        let info = self.relay.info().await?;
        let issued = self.relay.certificate().await?;
        issued.check(&info.certificate_key).map_err(|_| SdkError::State("the relay's certificate does not check out".into()))?;
        let mut inner = self.inner.lock().await;
        if inner.state.relay.is_none() {
            inner.state.relay =
                Some(RelayKeys { certificate_key: info.certificate_key, credential_key: info.credential_key, limits: info.limits });
        }
        inner.state.certificate = Some(issued);
        self.persist(&inner);
        Ok(())
    }

    pub fn device_id(&self) -> String {
        self.identity.device_id.clone()
    }

    pub fn name(&self) -> String {
        self.identity.name.clone()
    }

    pub fn kind(&self) -> DeviceKind {
        self.identity.kind
    }

    pub fn relay_url(&self) -> String {
        self.identity.relay_url.clone()
    }

    pub(crate) fn persist(&self, inner: &Inner) {
        if inner.deleted {
            return;
        }
        match inner.mls.snapshot().and_then(|snapshot| inner.state.encode(snapshot)) {
            Ok(bytes) => self.host.save_state(bytes),
            Err(error) => self.host.on_event(ClientEvent::Error { message: format!("state not saved: {error}") }),
        }
    }

    pub async fn export_state(&self) -> Result<Vec<u8>, SdkError> {
        let inner = self.inner.lock().await;
        inner.state.encode(inner.mls.snapshot()?)
    }

    /// The device a saved state blob belongs to, as an owner entry for another device.
    pub fn owner_from_state(state: &[u8]) -> Result<Owner, SdkError> {
        let identity = match Persisted::decode(state)? {
            Decoded::Current(persisted, _) => persisted.identity,
            Decoded::Upgraded(upgraded) => upgraded.identity,
        };
        Ok(Owner { device_id: identity.device_id, public_key: identity.public_key })
    }

    /// Devices whose join requests this device approves without asking, such as its owner,
    /// as long as the request carries the owner's key.
    pub async fn set_owners(&self, owners: Vec<Owner>) {
        let mut inner = self.inner.lock().await;
        inner.state.auto_approve.owners = owners;
        self.persist(&inner);
    }

    /// The rooms: those the person pinned first, the latest pinned on top, then the most recently
    /// active.
    pub async fn rooms(&self) -> Vec<RoomInfo> {
        let mut rooms: Vec<RoomInfo> = self.inner.lock().await.state.rooms.values().map(RoomState::info).collect();
        rooms.sort_by(|a, b| {
            let pinned = b.pinned_at_ms.cmp(&a.pinned_at_ms);
            pinned.then_with(|| b.last_activity_ms.cmp(&a.last_activity_ms)).then_with(|| a.room_id.cmp(&b.room_id))
        });
        rooms
    }

    pub async fn room(&self, room_id: &str) -> Result<RoomInfo, SdkError> {
        Ok(self.inner.lock().await.room(room_id)?.info())
    }

    /// Messages of a room with a seq above `after_seq`, oldest first, the person's own with how
    /// far they got. Messages still in the outbox come from `outbox`.
    pub async fn messages(&self, room_id: &str, after_seq: u64) -> Result<Vec<ChatMessage>, SdkError> {
        let inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let reached = room.reached();
        Ok(room.visible().filter(|message| message.seq > after_seq).map(|message| room.view(message, reached)).collect())
    }
}

/// A device saved by Buccanet 1: it keeps its keys and owners and leaves rooms that lived on the
/// first relay protocol.
fn upgraded_inner(upgraded: Upgraded) -> Result<Inner, SdkError> {
    check_relay_url(&upgraded.identity.relay_url)?;
    let mls = MlsEngine::restore(&upgraded.identity.device_id, &upgraded.identity.public_key, upgraded.snapshot)?;
    for group_id in &upgraded.old_groups {
        let _ = mls.delete_group(group_id);
    }
    let mut state = Persisted::new(upgraded.identity);
    state.auto_approve = upgraded.owners;
    pin_new(&mut state.pins, &[Leaf { device_id: state.identity.device_id.clone(), signature_key: mls.public_key() }]);
    Ok(Inner { state, mls, stream_id: None, deleted: false })
}
