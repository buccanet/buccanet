//! Joining a room: invite links that carry the admins' request keys, join requests sealed to
//! those keys, and the Welcome that arrives once an admin approves.

use buccanet_credentials::context;
use buccanet_protocol::api::{JoinRequested, RequestJoin, RequestState, RequestStatus, WatchRequest, codes};
use buccanet_protocol::crypto::{random, sha256};
use buccanet_protocol::join_seal::{self, JoinPayload};
use std::future::Future;

use crate::client::{Client, Inner, JoinPending};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::invites::{InviteLink, with_keys};
use crate::processing::{Action, Outcome, reconcile};
use crate::room_state::RoomState;
use crate::state::OwnRequest;
use crate::time::now_secs;
use crate::trust::{key_change, pin_new};

fn crypto_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::State(format!("crypto: {error}"))
}

/// The invite links a room keeps, the newest ones.
const INVITE_LINKS_KEPT: usize = 20;

/// A room as a person sees it from an invite link, before joining.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomPreview {
    pub room_id: String,
    /// The room's name, from the link; none for an older link or a room without one.
    pub title: Option<String>,
    pub member_count: u32,
    /// An admin decides on each request.
    pub approval: bool,
    pub expires_at: String,
    /// This device is in the room already: apps offer to open it instead of joining.
    pub joined: bool,
}

impl Client {
    /// A reusable invite link, valid seven days, every join still subject to approval. Its
    /// fragment carries the admins' request keys, which the relay never receives: the keys the
    /// admins announced inside the room that the relay also lists, so a key the relay slipped in
    /// is left out.
    pub async fn create_invite(&self, room_id: &str) -> Result<String, SdkError> {
        let (access, announced, title) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            // Direct chats and a person's devices room are named by who is in them: no name goes.
            let title = room.title.clone().filter(|_| room.kind.is_none());
            (room.access(), room.admin_keys.values().map(|key| key.request_key.clone()).collect::<Vec<_>>(), title)
        };
        let created = self.relay.create_invite(room_id, &access).await?;
        let view = self.relay.room(room_id, &access).await?;
        let keys: Vec<Vec<u8>> = view.admins.into_iter().map(|admin| admin.request_key).filter(|key| announced.contains(key)).collect();
        if keys.is_empty() {
            // A room's admins announce their keys a moment after it is made or after a promotion.
            return Err(SdkError::AdminPending);
        }
        let link = with_keys(&created.url, &keys, title.as_deref());
        let made = crate::invite_links::InviteLinkInfo { invite_id: created.invite_id, link: link.clone(), expires_at: created.expires_at };
        let mut inner = self.inner.lock().await;
        if let Ok(room) = inner.room_mut(room_id) {
            room.invite_links.push(made);
            let kept = room.invite_links.len().saturating_sub(INVITE_LINKS_KEPT);
            room.invite_links.drain(..kept);
            self.persist(&inner);
        }
        Ok(link)
    }

    /// What a person sees before joining from a link: the room's name the link carries, how many
    /// are in it, whether an admin decides, and until when the link works. An expired or revoked
    /// link fails with the code `invite_expired`.
    pub async fn preview_invite(&self, link: &str) -> Result<RoomPreview, SdkError> {
        let link = InviteLink::parse(link)?;
        let seen = self.relay.preview(&link.token).await?;
        let joined = self.inner.lock().await.state.rooms.contains_key(&seen.room_id);
        Ok(RoomPreview {
            room_id: seen.room_id,
            title: link.title,
            member_count: seen.member_count,
            approval: seen.approval,
            expires_at: seen.expires_at,
            joined,
        })
    }

    /// Asks to join from an invite link; the Welcome arrives once an admin approves. The room
    /// takes the name the link carries from the moment it is joined.
    pub async fn join(&self, link: &str) -> Result<JoinPending, SdkError> {
        let title = InviteLink::parse(link)?.title;
        self.join_invited(link, title).await
    }

    async fn join_link(&self, link: &str) -> Result<JoinPending, SdkError> {
        let link = InviteLink::parse(link)?;
        let preview = self.relay.preview(&link.token).await?;
        let keys = if link.request_keys.is_empty() { preview.request_keys } else { link.request_keys };
        let token = link.token.clone();
        self.request_join(&preview.room_id, &keys, |body| async move { self.relay.request_join(&token, &body).await }).await
    }

    /// Asks to join from an invitation, keeping the room's name it gave for the moment of joining.
    pub(crate) async fn join_invited(&self, link: &str, title: Option<String>) -> Result<JoinPending, SdkError> {
        let pending = self.join_link(link).await?;
        if title.is_none() {
            return Ok(pending);
        }
        let mut inner = self.inner.lock().await;
        if let Some(own) = inner.state.requests.iter_mut().find(|own| own.room_id == pending.room_id) {
            own.title = title;
        }
        self.persist(&inner);
        Ok(pending)
    }

    /// Asks to join with `send`. A device that asked already and still waits keeps that request,
    /// so the admins see one request per device; a device already in the room asks nothing.
    pub(crate) async fn request_join<F, Fut>(&self, room_id: &str, request_keys: &[Vec<u8>], send: F) -> Result<JoinPending, SdkError>
    where
        F: FnOnce(RequestJoin) -> Fut,
        Fut: Future<Output = Result<JoinRequested, SdkError>>,
    {
        if request_keys.is_empty() {
            return Err(SdkError::Invalid("this room names no admin to ask".into()));
        }
        self.ready().await?;
        let own = self.inner.lock().await.state.requests.iter().find(|request| request.room_id == room_id).cloned();
        if let Some(own) = own
            && self.check_request(&own).await?
        {
            return Ok(JoinPending { room_id: own.room_id, request_id: own.request_id });
        }
        // Checking the request may have just let this device in.
        if self.inner.lock().await.state.rooms.contains_key(room_id) {
            return Err(SdkError::AlreadyMember(room_id.into()));
        }
        let own = self.send_request(room_id, request_keys, send).await?;
        self.follow_request(WatchRequest { request_id: own.request_id.clone(), secret: own.secret }).await?;
        Ok(JoinPending { room_id: own.room_id, request_id: own.request_id })
    }

    /// Seals a fresh key package, this device's certificate and its profile to the admins'
    /// request keys, sends them with `send`, and keeps the request with its secret.
    async fn send_request<F, Fut>(&self, room_id: &str, request_keys: &[Vec<u8>], send: F) -> Result<OwnRequest, SdkError>
    where
        F: FnOnce(RequestJoin) -> Fut,
        Fut: Future<Output = Result<JoinRequested, SdkError>>,
    {
        let limit = self.inner.lock().await.relay_keys()?.limits.join;
        let presentation = self.present(&context::join(room_id, now_secs() / 86_400), limit, 1).await?.remove(0);
        let (sealed, secret) = {
            let mut inner = self.inner.lock().await;
            let payload = join_payload(&mut inner)?;
            self.persist(&inner);
            (join_seal::seal(&payload, room_id, request_keys).map_err(crypto_error)?, random(32).map_err(crypto_error)?)
        };
        let wake = self.request_wake().await;
        let requested = send(RequestJoin { sealed, secret_hash: sha256(&secret), presentation, wake }).await?;
        let own = OwnRequest { room_id: requested.room_id, request_id: requested.request_id, secret, title: None };
        let mut inner = self.inner.lock().await;
        inner.state.requests.retain(|request| request.room_id != own.room_id);
        inner.state.requests.push(own.clone());
        self.persist(&inner);
        Ok(own)
    }

    /// Asks the relay where this device's join requests stand.
    pub(crate) async fn check_requests(&self) -> Result<(), SdkError> {
        let requests = self.inner.lock().await.state.requests.clone();
        for own in requests {
            self.check_request(&own).await?;
        }
        Ok(())
    }

    /// Asks the relay where one of this device's requests stands, and acts on its answer. True
    /// while the request waits.
    async fn check_request(&self, own: &OwnRequest) -> Result<bool, SdkError> {
        match self.relay.request_status(&own.request_id, &own.secret).await {
            Ok(status) => {
                let waiting = status.state == RequestState::Pending;
                self.on_request_status(&own.request_id, status).await;
                Ok(waiting)
            }
            // The relay deletes a request two days after it arrives.
            Err(error) if error.relay_code() == Some(codes::NOT_FOUND) => {
                let mut inner = self.inner.lock().await;
                inner.state.requests.retain(|request| request.request_id != own.request_id);
                self.persist(&inner);
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    /// Joins the room of an approved request, or drops a rejected one.
    pub(crate) async fn on_request_status(&self, request_id: &str, status: RequestStatus) {
        let outcome = {
            let mut inner = self.inner.lock().await;
            let Some(own) = inner.state.requests.iter().find(|own| own.request_id == request_id).cloned() else { return };
            let outcome = match status.state {
                RequestState::Pending => return,
                // A device already in the room sent this request again, and an admin closed it.
                RequestState::Rejected if inner.state.rooms.contains_key(&own.room_id) => Outcome::default(),
                RequestState::Rejected => {
                    Outcome::event(ClientEvent::JoinRejected { room_id: own.room_id.clone(), request_id: request_id.into() })
                }
                RequestState::Approved => welcomed(&mut inner, &own, status),
            };
            inner.state.requests.retain(|request| request.request_id != request_id);
            self.persist(&inner);
            outcome
        };
        self.deliver(outcome).await;
    }
}

/// What this device seals in a join request: a fresh key package, its certificate and profile.
fn join_payload(inner: &mut Inner) -> Result<JoinPayload, SdkError> {
    let certificate = inner.state.certificate.clone().ok_or_else(|| SdkError::State("this device has no relay certificate".into()))?;
    let profile = inner
        .state
        .profiles
        .get(&inner.state.identity.device_id)
        .cloned()
        .ok_or_else(|| SdkError::State("this device has no signed profile".into()))?;
    Ok(JoinPayload { key_package: inner.mls.key_package()?, certificate, profile, card: inner.own_card().ok() })
}

/// Joins from the Welcome of an approved request.
fn welcomed(inner: &mut Inner, own: &OwnRequest, status: RequestStatus) -> Outcome {
    let room_id = own.room_id.clone();
    let (Some(welcome), Some(policy), Some(start_seq)) = (status.welcome, status.policy, status.start_seq) else {
        return Outcome::error(format!("room {room_id}: the approval holds no Welcome"));
    };
    if inner.state.rooms.contains_key(&room_id) {
        return Outcome::default();
    }
    let joined = match inner.mls.join(&welcome) {
        Ok(joined) => joined,
        Err(error) => return Outcome::error(format!("joining room {room_id}: {error}")),
    };
    if let Some(changed) = key_change(&inner.state.pins, &joined.members) {
        let message = format!("refused room {room_id}: {} presents a signing key that differs from the one first seen", changed.device_id);
        let _ = inner.mls.delete_group(&joined.group_id);
        return Outcome::error(message);
    }
    pin_new(&mut inner.state.pins, &joined.members);
    let post_limit = status.post_limit;
    let room = match joined_room(inner, &room_id, Arrival { policy, start_seq, post_limit }, joined) {
        Ok(room) => room,
        Err(error) => return Outcome::error(format!("joining room {room_id}: {error}")),
    };
    let room = RoomState { title: own.title.clone(), ..room };
    let info = room.info();
    inner.state.rooms.insert(room_id.clone(), room);
    reconcile(inner, &room_id);
    Outcome { events: vec![ClientEvent::JoinedRoom { room: info }], actions: arrival_actions(inner, &room_id) }
}

/// What a device does in a room it just joined: follow it, introduce itself, and read the room's
/// view. In a direct chat it introduces itself once the commit that makes it an admin lands.
fn arrival_actions(inner: &Inner, room_id: &str) -> Vec<Action> {
    let introduce = inner.state.rooms.get(room_id).is_some_and(|room| !room.awaits_promotion());
    let follow = Action::Follow { room_id: room_id.into() };
    let announce = introduce.then(|| Action::AnnounceProfile { room_id: room_id.into() });
    [Some(follow), announce, Some(Action::RefreshRoom { room_id: room_id.into() })].into_iter().flatten().collect()
}

/// What an approval says of the room a device enters.
struct Arrival {
    policy: buccanet_protocol::api::RoomPolicy,
    start_seq: u64,
    post_limit: Option<u32>,
}

fn joined_room(inner: &Inner, room_id: &str, arrival: Arrival, joined: crate::mls::Joined) -> Result<RoomState, SdkError> {
    let Arrival { policy, start_seq, post_limit } = arrival;
    let limits = inner.relay_keys()?.limits;
    Ok(RoomState {
        room_id: room_id.to_string(),
        epoch: inner.mls.epoch(&joined.group_id)?,
        access: inner.mls.access(&joined.group_id)?,
        member_secret: random(32).map_err(crypto_error)?,
        group_id: joined.group_id,
        title: None,
        policy,
        admin: false,
        start_seq,
        last_seq: start_seq.saturating_sub(1),
        read_seq: 0,
        members: Vec::new(),
        messages: Vec::new(),
        pending: Vec::new(),
        opened: Vec::new(),
        history_imported: false,
        listed: false,
        settings_in_group: false,
        post_limit: post_limit.unwrap_or(limits.post),
        rules: None,
        admin_id: joined.welcomer,
        admins: Vec::new(),
        sealed: 0,
        announced: 0,
        carded: 0,
        photo_announced: 0,
        kind: None,
        expected: Vec::new(),
        peer: None,
        admin_key: None,
        admin_keys: Default::default(),
        admin_key_unregistered: false,
        agent_run: 0,
        pending_commit: None,
        notifications: Default::default(),
        notifications_chosen: false,
        silenced: Default::default(),
        activity_ms: crate::time::now_ms(),
        outbox: Vec::new(),
        positions: Default::default(),
        position_steps: Default::default(),
        draft: None,
        draft_reply: None,
        changes: Vec::new(),
        marks: Default::default(),
        prefs: Default::default(),
        media: Default::default(),
        details: Default::default(),
        cold: Default::default(),
        welcome_owed: false,
        stranger: false,
        peer_name: None,
        invite_links: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::{Limits, RequestState};
    use buccanet_protocol::control::RoomSettings;
    use buccanet_protocol::kind::RoomKind;
    use buccanet_protocol::log::{LogBody, LogEntry, MessageKind};

    use super::*;
    use crate::commits::tests::device;
    use crate::mls::ExpectedJoiner;
    use crate::processing::apply_entry;
    use crate::state::RelayKeys;

    const GROUP: &[u8] = b"room-group";

    fn introduces(outcome: &Outcome) -> bool {
        outcome.actions.iter().any(|action| matches!(action, Action::AnnounceProfile { .. }))
    }

    /// Bob makes a room of `kind` and lets Ada in; returns Bob's device and what Ada's Welcome brings her.
    fn let_in(ada: &mut Inner, kind: Option<&RoomKind>) -> (Inner, Outcome) {
        let bob = device("bob");
        let settings = RoomSettings::new(crate::room_state::tests::room().policy, false);
        bob.mls.create_group(GROUP, settings, kind).unwrap();
        let package = ada.mls.key_package().unwrap();
        let (_, welcome) = bob.mls.add_member(GROUP, &package, ExpectedJoiner { device_id: "ada", pinned_key: None }).unwrap();
        bob.mls.merge_pending(GROUP).unwrap();
        let limits = Limits {
            post_listed: 5,
            post: 30,
            join: 5,
            create: 5,
            bytes_per_presentation: 16_384,
            mailbox: 3,
            letter: 10,
            handle: 5,
            handle_claim: 5,
            media: 0,
        };
        ada.state.relay = Some(RelayKeys { certificate_key: Vec::new(), credential_key: Vec::new(), limits });
        let own = OwnRequest { room_id: "r".into(), request_id: "q".into(), secret: Vec::new(), title: None };
        let status = RequestStatus {
            room_id: "r".into(),
            state: RequestState::Approved,
            welcome: Some(welcome),
            policy: Some(settings.policy),
            start_seq: Some(4),
            post_limit: None,
        };
        let joined = welcomed(ada, &own, status);
        (bob, joined)
    }

    #[test]
    fn a_device_let_into_a_direct_chat_introduces_itself_once_an_admin() {
        let mut ada = device("ada");
        let kind = RoomKind::Direct { persons: ["bob person".into(), "ada person".into()] };
        let (bob, joined) = let_in(&mut ada, Some(&kind));
        assert!(matches!(joined.events.as_slice(), [ClientEvent::JoinedRoom { .. }]));
        assert!(!introduces(&joined), "a message sealed in the Welcome's epoch would meet the promotion commit at the relay");
        let settings = RoomSettings::new(crate::room_state::tests::room().policy, false);
        let promotion = bob.mls.set_control(GROUP, &["bob".into(), "ada".into()], settings).unwrap();
        let body = LogBody::Message { kind: MessageKind::Commit, mls_message: promotion, next_access_hash: None };
        let promoted = apply_entry(&mut ada, "r", LogEntry { seq: 4, epoch: 1, body });
        assert!(!promoted.events.iter().any(|event| matches!(event, ClientEvent::Error { .. })));
        assert!(ada.room("r").unwrap().admin);
        assert!(introduces(&promoted), "the device introduces itself in the epoch its promotion opened");
    }

    #[test]
    fn a_device_let_into_a_group_introduces_itself_at_once() {
        let mut ada = device("ada");
        let (_, joined) = let_in(&mut ada, None);
        assert!(introduces(&joined));
    }
}
