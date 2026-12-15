//! The admin side of joining: an admin opens the sealed requests of its rooms, checks who asks,
//! and approves with an MLS commit whose next epoch's token hash goes to the relay, or rejects.

use std::collections::BTreeSet;

use buccanet_protocol::access::access_hash;
use buccanet_protocol::api::{AdminAction, PendingRequest};
use buccanet_protocol::certificate::DeviceCertificate;
use buccanet_protocol::framing::key_package_owner;
use buccanet_protocol::join_seal::{self, JoinPayload};

use buccanet_protocol::kind::RoomKind;
use buccanet_protocol::person::PersonDevice;

use crate::client::{Client, Inner};
use crate::commits::PendingCommit;
use crate::error::SdkError;
use crate::events::{ClientEvent, PendingJoin};
use crate::mls::ExpectedJoiner;
use crate::processing::{Action, Outcome, on_decided};
use crate::room_state::OpenedRequest;
use crate::trust::pinned_key;

/// Why an opened request cannot be let in: its certificate, key package and profile must name
/// the same device and key, and the certificate must be the relay's.
fn check_payload(inner: &Inner, payload: &JoinPayload) -> Result<(), String> {
    let relay = inner.relay_keys().map_err(|error| error.to_string())?;
    let certificate = &payload.certificate;
    certificate.check(&relay.certificate_key).map_err(|_| "its relay certificate does not check out".to_string())?;
    let owner = key_package_owner(&payload.key_package).map_err(|error| error.to_string())?;
    if owner.identity != certificate.device_id || owner.signature_key != certificate.public_key {
        return Err("its key package belongs to another device".into());
    }
    let profile = &payload.profile;
    let signed = inner.mls.verify(&profile.content(), &certificate.public_key, &profile.signature);
    if profile.device_id != certificate.device_id || !signed {
        return Err("its profile is not signed by the device".into());
    }
    Ok(())
}

impl Client {
    /// Fetches the requests waiting in a room this device administers and opens the new ones.
    /// A new admin opens none until the relay knows its admin key; the other admins open them.
    pub(crate) async fn open_requests(&self, room_id: &str) -> Result<(), SdkError> {
        if !self.admin_key_registered(room_id).await? {
            return Ok(());
        }
        let waiting: Vec<PendingRequest> = self.admin_request(room_id, AdminAction::Requests).await?;
        let (outcome, invalid) = {
            let mut inner = self.inner.lock().await;
            let mut outcome = close_unlisted(&mut inner, room_id, &waiting)?;
            let (opened, invalid) = open_new(&mut inner, room_id, waiting)?;
            outcome.events.extend(opened.events);
            outcome.actions.extend(opened.actions);
            self.persist(&inner);
            (outcome, invalid)
        };
        for request_id in invalid {
            self.reject(room_id, &request_id).await?;
        }
        self.deliver(outcome).await;
        self.close_moot_requests(room_id).await
    }

    /// Declines the opened requests of devices already in the room, such as a second request
    /// sent before the first was let in: the device is in, and nothing is left to decide.
    pub(crate) async fn close_moot_requests(&self, room_id: &str) -> Result<(), SdkError> {
        let moot: Vec<String> = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            room.opened
                .iter()
                .filter(|opened| room.member(&opened.payload.certificate.device_id).is_some())
                .map(|opened| opened.request_id.clone())
                .collect()
        };
        for request_id in moot {
            self.reject(room_id, &request_id).await?;
        }
        Ok(())
    }

    /// Join requests waiting in a room this device administers, opened.
    pub async fn pending_requests(&self, room_id: &str) -> Result<Vec<PendingJoin>, SdkError> {
        self.open_requests(room_id).await?;
        Ok(self.inner.lock().await.room(room_id)?.pending.clone())
    }

    /// Adds the requester with an MLS commit, then welcomes it. A requester already in the room
    /// is in: its request closes with nothing to commit.
    pub async fn approve(&self, room_id: &str, request_id: &str) -> Result<(), SdkError> {
        let opened = self.inner.lock().await.room(room_id)?.opened.iter().any(|opened| opened.request_id == request_id);
        if !opened {
            self.open_requests(room_id).await?;
        }
        let (joiner, member) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let joiner = room.opened.iter().find(|opened| opened.request_id == request_id).map(|opened| opened.payload.certificate.clone());
            let member = joiner.as_ref().is_some_and(|certificate| room.member(&certificate.device_id).is_some());
            (joiner, member)
        };
        if member {
            return self.reject(room_id, request_id).await;
        }
        let merged = self.retrying(|| self.commit_add(room_id, request_id)).await?;
        self.owe_welcome(room_id, true).await;
        self.deliver(merged).await;
        self.admitted(room_id, joiner).await
    }

    /// Sends what a member just let in needs: profiles and cards first, so the joiner names the
    /// sharer of the history it receives next, then the room's details and history, and photos.
    async fn welcome(&self, room_id: &str) -> Result<(), SdkError> {
        self.share_profiles(room_id).await?;
        self.share_cards(room_id).await?;
        self.share_history(room_id).await?;
        self.share_photos(room_id).await;
        self.owe_welcome(room_id, false).await;
        Ok(())
    }

    /// Finishes the welcomes this device started before it stopped.
    pub(crate) async fn welcome_owed(&self) {
        let owed: Vec<String> =
            self.inner.lock().await.state.rooms.values().filter(|room| room.welcome_owed).map(|room| room.room_id.clone()).collect();
        for room_id in owed {
            if let Err(error) = self.welcome(&room_id).await {
                tracing::warn!("room {room_id}: welcome: {error}");
            }
        }
    }

    async fn owe_welcome(&self, room_id: &str, owed: bool) {
        let mut inner = self.inner.lock().await;
        if let Ok(room) = inner.room_mut(room_id) {
            room.welcome_owed = owed;
            self.persist(&inner);
        }
    }

    /// Passes on every member's profile, card and photo, and recent history, to a member just let in.
    pub(crate) async fn admitted(&self, room_id: &str, joiner: Option<DeviceCertificate>) -> Result<(), SdkError> {
        self.owe_welcome(room_id, true).await;
        self.follow_room(room_id).await?;
        let (direct, devices, promoted) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let promoted = joiner.as_ref().is_some_and(|certificate| room.is_admin(&certificate.device_id));
            (room.peer.is_some(), matches!(room.kind, Some(RoomKind::Devices { .. })), promoted)
        };
        if let Some(certificate) = joiner.as_ref().filter(|_| direct && !promoted) {
            // In a direct chat every device of both persons is an admin, so either side admits its own new devices.
            // The joiner introduces itself once this commit lands, so it comes before anything else is sent.
            self.set_admin(room_id, &certificate.device_id, true).await?;
        }
        self.welcome(room_id).await?;
        // Another request the joiner sent while it waited has nothing left to decide.
        self.close_moot_requests(room_id).await?;
        match joiner {
            // A device let into the person's devices room is proposed for the person's roster.
            Some(certificate) if devices => {
                let device = PersonDevice { device_id: certificate.device_id.clone(), public_key: certificate.public_key.clone() };
                self.propose_device(room_id, device, certificate).await
            }
            _ => Ok(()),
        }
    }

    async fn commit_add(&self, room_id: &str, request_id: &str) -> Result<Outcome, SdkError> {
        self.admin_ready(room_id).await?;
        let mut inner = self.inner.lock().await;
        let room = inner.room(room_id)?;
        let opened = room.opened.iter().find(|opened| opened.request_id == request_id).cloned();
        let payload = opened.ok_or_else(|| SdkError::Invalid(format!("request {request_id} is not pending")))?.payload;
        let group_id = room.group_id.clone();
        let device_id = payload.certificate.device_id.clone();
        let owner_key =
            inner.state.auto_approve.owners.iter().find(|owner| owner.device_id == device_id).map(|owner| owner.public_key.clone());
        let pinned = owner_key.or_else(|| pinned_key(&inner.state.pins, &device_id));
        let expected = ExpectedJoiner { device_id: &device_id, pinned_key: pinned.as_deref() };
        let (commit, welcome) = inner.mls.add_member(&group_id, &payload.key_package, expected)?;
        let next_access_hash = access_hash(&inner.mls.pending_access(&group_id)?);
        let pending = PendingCommit::of(&commit, Some(request_id.into()));
        let action = AdminAction::Approve { request_id: request_id.into(), commit, welcome, next_access_hash };
        self.post_commit(&mut inner, room_id, pending, action).await
    }

    pub async fn reject(&self, room_id: &str, request_id: &str) -> Result<(), SdkError> {
        let _: serde_json::Value = self.admin_request(room_id, AdminAction::Reject { request_id: request_id.into() }).await?;
        let mut inner = self.inner.lock().await;
        let room = inner.room_mut(room_id)?;
        room.pending.retain(|pending| pending.request_id != request_id);
        room.opened.retain(|opened| opened.request_id != request_id);
        self.persist(&inner);
        Ok(())
    }
}

/// Who a room lets in on its own: its owners, the devices it expects, everyone when it needs no
/// approval, and in a direct chat the devices of its two persons only.
struct Gate {
    owners: Vec<(String, Vec<u8>)>,
    automatic: bool,
    expected: Vec<PersonDevice>,
    direct: bool,
    devices: bool,
}

impl Gate {
    fn of(inner: &Inner, room: &crate::room_state::RoomState) -> Self {
        Self {
            owners: inner.state.auto_approve.owners.iter().map(|owner| (owner.device_id.clone(), owner.public_key.clone())).collect(),
            automatic: !room.policy.approval,
            expected: room.expected.clone(),
            direct: room.peer.is_some(),
            devices: matches!(room.kind, Some(RoomKind::Devices { .. })),
        }
    }
}

/// Opens the requests not opened yet. Returns the events and approvals they bring, and the
/// requests that do not check out, to reject.
fn open_new(inner: &mut Inner, room_id: &str, waiting: Vec<PendingRequest>) -> Result<(Outcome, Vec<String>), SdkError> {
    let room = inner.room(room_id)?;
    let pairs = room.request_pairs();
    if pairs.is_empty() {
        return Ok((Outcome::default(), Vec::new()));
    }
    let known: Vec<String> = room.opened.iter().map(|opened| opened.request_id.clone()).collect();
    let gate = Gate::of(inner, room);
    let (mut outcome, mut invalid) = (Outcome::default(), Vec::new());
    for request in waiting.into_iter().filter(|request| !known.contains(&request.request_id)) {
        let opened = pairs.iter().find_map(|pair| join_seal::open(&request.sealed, room_id, &pair.private, &pair.public).ok());
        let Some(payload) = opened else { continue };
        if let Err(reason) = check_payload(inner, &payload) {
            outcome.events.push(ClientEvent::Error { message: format!("room {room_id}: a join request was turned down, {reason}") });
            invalid.push(request.request_id);
            continue;
        }
        let room = inner.room(room_id)?;
        // A device already in the room has nothing to ask, as when an older app asked again.
        if room.member(&payload.certificate.device_id).is_some() {
            invalid.push(request.request_id);
            continue;
        }
        invalid.extend(superseded(room, &payload.certificate.device_id));
        let Some((pending, approve)) = open_one(inner, room_id, &gate, &request.request_id, payload)? else {
            invalid.push(request.request_id);
            continue;
        };
        if approve {
            outcome.actions.push(Action::Approve { room_id: room_id.into(), request_id: request.request_id });
        }
        outcome.events.push(ClientEvent::JoinRequested { request: pending });
    }
    Ok((outcome, invalid))
}

/// Closes the requests this device holds that the relay no longer lists as waiting: another
/// admin decided them while this device was away, or the relay deleted them after two days.
fn close_unlisted(inner: &mut Inner, room_id: &str, waiting: &[PendingRequest]) -> Result<Outcome, SdkError> {
    let mut outcome = Outcome::default();
    for request_id in unlisted(inner.room(room_id)?, waiting) {
        outcome.events.extend(on_decided(inner, room_id, &request_id).events);
    }
    Ok(outcome)
}

/// The ids of the requests the room holds, opened or pending, that `waiting` leaves out.
fn unlisted(room: &crate::room_state::RoomState, waiting: &[PendingRequest]) -> BTreeSet<String> {
    let held = room.opened.iter().map(|opened| &opened.request_id).chain(room.pending.iter().map(|pending| &pending.request_id));
    held.filter(|id| !waiting.iter().any(|request| request.request_id == **id)).cloned().collect()
}

/// The requests a device sent before the one it sends now. An older app asks again while it
/// waits and follows its newest request only, so letting it in through an older one would leave
/// it outside: the older ones close.
fn superseded(room: &crate::room_state::RoomState, device_id: &str) -> Vec<String> {
    room.opened.iter().filter(|opened| opened.payload.certificate.device_id == device_id).map(|opened| opened.request_id.clone()).collect()
}

/// Records a request that checks out as pending. Returns it and whether the room lets it in on
/// its own, or nothing for a request the room refuses.
fn open_one(
    inner: &mut Inner,
    room_id: &str,
    gate: &Gate,
    request_id: &str,
    payload: JoinPayload,
) -> Result<Option<(PendingJoin, bool)>, SdkError> {
    // The card shows the person behind the device, once it checks out and lists that device.
    if let Some(card) = payload.card.clone().filter(|card| card_lists(card, &payload.certificate.device_id)) {
        inner.adopt_card(card);
    }
    let certificate = &payload.certificate;
    let owner = gate.owners.iter().any(|(id, key)| *id == certificate.device_id && *key == certificate.public_key);
    let invited =
        gate.expected.iter().any(|device| device.device_id == certificate.device_id && device.public_key == certificate.public_key)
            || (gate.direct && inner.on_direct_roster(room_id, &certificate.device_id, &certificate.public_key));
    // A direct chat takes the devices of its two persons only; its invite link names no one else.
    if gate.direct && !invited && !owner {
        return Ok(None);
    }
    let pending = PendingJoin {
        room_id: room_id.into(),
        request_id: request_id.into(),
        device_id: certificate.device_id.clone(),
        name: payload.profile.name.clone(),
        kind: payload.profile.kind,
        code: gate.devices.then(|| crate::devices::device_code(&certificate.public_key, room_id)),
    };
    let room = inner.room_mut(room_id)?;
    room.opened.push(OpenedRequest { request_id: request_id.into(), payload });
    room.pending.push(pending.clone());
    Ok(Some((pending, gate.automatic || owner || invited)))
}

/// True when the card's roster lists the device.
fn card_lists(card: &buccanet_protocol::person::PersonCard, device_id: &str) -> bool {
    buccanet_protocol::person::verify_chain(&card.chain).is_ok_and(|roster| roster.device(device_id).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use buccanet_protocol::api::DeviceKind;
    use buccanet_protocol::profile::Profile;

    fn opened(request_id: &str, device_id: &str) -> OpenedRequest {
        let profile =
            Profile { device_id: device_id.into(), name: "Eve".into(), kind: DeviceKind::Human, version: 1, signature: vec![1; 64] };
        let certificate = DeviceCertificate { device_id: device_id.into(), public_key: vec![2; 32], signature: vec![3; 64] };
        OpenedRequest { request_id: request_id.into(), payload: JoinPayload { key_package: vec![4; 10], certificate, profile, card: None } }
    }

    #[test]
    fn a_device_asking_again_closes_its_own_older_requests_only() {
        let mut room = crate::room_state::tests::room();
        room.opened = vec![opened("first", "eve"), opened("other", "bob"), opened("second", "eve")];
        assert_eq!(superseded(&room, "eve"), vec!["first".to_string(), "second".to_string()]);
        assert!(superseded(&room, "ada").is_empty());
    }

    #[test]
    fn a_request_the_relay_no_longer_lists_closes() {
        let mut room = crate::room_state::tests::room();
        room.opened = vec![opened("decided", "eve"), opened("waiting", "bob")];
        let pending = |request_id: &str| PendingJoin {
            room_id: "r".into(),
            request_id: request_id.into(),
            device_id: "d".into(),
            name: "Eve".into(),
            kind: DeviceKind::Human,
            code: None,
        };
        room.pending = vec![pending("decided"), pending("expired"), pending("waiting")];
        let waiting = vec![PendingRequest { request_id: "waiting".into(), sealed: Vec::new(), created_at: String::new() }];
        let expected: BTreeSet<String> = ["decided", "expired"].into_iter().map(String::from).collect();
        assert_eq!(unlisted(&room, &waiting), expected);
    }
}
