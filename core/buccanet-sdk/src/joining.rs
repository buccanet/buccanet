//! Joining a room: invite links that carry the admins' request keys, join requests sealed to
//! those keys, and the Welcome that arrives once an admin approves.

use buccanet_credentials::context;
use buccanet_protocol::api::{JoinRequested, RequestJoin, RequestState, RequestStatus, WatchRequest, codes};
use buccanet_protocol::crypto::{random, sha256};
use buccanet_protocol::join_seal::{self, JoinPayload};
use std::future::Future;

use crate::arrival::welcomed;
use crate::client::{Client, Inner, JoinPending};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::invites::{InviteLink, with_keys};
use crate::processing::Outcome;
use crate::state::OwnRequest;
use crate::time::now_secs;

pub(crate) fn crypto_error(error: impl std::fmt::Display) -> SdkError {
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
    /// The join requests this device sent that still wait for an admin, oldest first, so an app
    /// shows them after a restart too. Each leaves once its room arrives or the request is turned down.
    pub async fn waiting_joins(&self) -> Vec<JoinPending> {
        self.inner.lock().await.state.requests.iter().map(JoinPending::of).collect()
    }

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
            return Ok(JoinPending::of(&own));
        }
        // Checking the request may have just let this device in.
        if self.inner.lock().await.state.rooms.contains_key(room_id) {
            return Err(SdkError::AlreadyMember(room_id.into()));
        }
        let own = self.send_request(room_id, request_keys, send).await?;
        let pending = JoinPending::of(&own);
        self.follow_request(WatchRequest { request_id: own.request_id, secret: own.secret }).await?;
        Ok(pending)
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
