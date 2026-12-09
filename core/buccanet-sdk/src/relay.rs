//! HTTP client of the relay API v2. The device token goes only to the routes that take it:
//! certificates, credentials, streams, reports and the deletion of the device. Room routes carry
//! an epoch's access token or an admin signature in their body, so nothing in a request names the
//! device.

use buccanet_protocol::admin_auth::Signed;
use buccanet_protocol::api::{
    Accepted, Access, CreateRoom, CredentialIssued, DeviceRegistered, ErrorBody, InviteCreated, InvitePreview, IssueCredential,
    JoinRequested, ListingView, PostMessage, PostSignal, RegisterDevice, RelayInfo, RequestJoin, RequestSecret, RequestStatus, RoomCreated,
    RoomView, Subscribe, Sync, SyncPage,
};
use buccanet_protocol::handle::{ClaimHandle, CreateHandle, HandleClaimed, HandleCreated};
use buccanet_protocol::mailbox::{CreateMailbox, DeleteLetters, PostLetter, WaitingLetters, WatchMailbox};
use buccanet_protocol::report::{FileReport, ReportFiled};
use buccanet_protocol::wake::{DeleteWake, RegisterMailboxWake, RegisterRoomWake};
use buccanet_protocol::{API_PREFIX, REVISION_HEADER};
use reqwest::{RequestBuilder, Response};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::SdkError;

#[derive(Clone)]
pub struct RelayClient {
    base: String,
    token: Option<String>,
    /// Requests that carry no device token: room traffic, previews and join requests.
    http: reqwest::Client,
    /// Requests that carry the device token, on connections of their own, so the relay cannot tie a device to the
    /// anonymous requests sent over the same connection. Browsers pool connections per origin whatever the client.
    device_http: reqwest::Client,
}

/// A client that names the protocol revision it speaks on every request.
fn http_client() -> reqwest::Client {
    let revision = reqwest::header::HeaderValue::from(buccanet_protocol::REVISION);
    let headers = reqwest::header::HeaderMap::from_iter([(reqwest::header::HeaderName::from_static(REVISION_HEADER), revision)]);
    let builder = reqwest::Client::builder().default_headers(headers);
    #[cfg(not(target_arch = "wasm32"))]
    let builder = builder.connect_timeout(std::time::Duration::from_secs(10));
    builder.build().expect("the HTTP client always builds")
}

/// How far a relay's host is from this device.
#[derive(PartialEq, PartialOrd)]
enum Reach {
    /// This machine: `localhost` or a loopback address.
    Loopback,
    /// A private network, or a name without a dot such as the container name `app`.
    Private,
    Public,
}

fn reach(url: &reqwest::Url) -> Reach {
    let (loopback, private) = match url.host() {
        Some(url::Host::Domain(domain)) => (domain == "localhost", !domain.contains('.')),
        Some(url::Host::Ipv4(ip)) => (ip.is_loopback(), ip.is_private()),
        Some(url::Host::Ipv6(ip)) => (ip.is_loopback(), ip.is_unique_local()),
        None => (false, false),
    };
    match (loopback, private) {
        (true, _) => Reach::Loopback,
        (false, true) => Reach::Private,
        (false, false) => Reach::Public,
    }
}

/// Whether the token may travel to `base`: over HTTPS anywhere, over plain HTTP up to `farthest`.
fn transport_allowed(base: &str, farthest: Reach) -> Result<bool, SdkError> {
    let url = reqwest::Url::parse(base).map_err(|_| SdkError::Invalid(format!("{base} is not a relay URL")))?;
    Ok(match url.scheme() {
        "https" => true,
        "http" => reach(&url) <= farthest,
        _ => false,
    })
}

/// A relay the device may send its token to, as its operator names it: HTTPS anywhere, plain
/// HTTP only on this machine or a private network, where a development relay runs or a service
/// reaches the relay of its own deployment by a container name such as `app`, a name without a
/// dot.
pub fn check_relay_url(base: &str) -> Result<(), SdkError> {
    match transport_allowed(base, Reach::Private)? {
        true => Ok(()),
        false => Err(SdkError::Invalid(format!("{base} must use https: the device token would travel in clear"))),
    }
}

/// A relay named by an invite link, which anyone can write: HTTPS, or plain HTTP on this machine
/// only. A link cannot point a device at a plain HTTP host of its network.
pub fn check_invite_relay(base: &str) -> Result<(), SdkError> {
    match transport_allowed(base, Reach::Loopback)? {
        true => Ok(()),
        false => Err(SdkError::Invalid(format!(
            "the invite link names {base}, which an invite link may name only over https or on this machine: name it with --relay or BUCCANET_RELAY if you trust it"
        ))),
    }
}

impl RelayClient {
    pub fn new(base: &str, token: Option<String>) -> Self {
        Self { base: base.trim_end_matches('/').to_string(), token, http: http_client(), device_http: http_client() }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{API_PREFIX}{path}", self.base)
    }

    /// Sends a request; the device token goes along only when `device` asks for it.
    async fn checked(&self, request: RequestBuilder, device: bool) -> Result<Response, SdkError> {
        let request = match (&self.token, device) {
            (Some(token), true) => request.bearer_auth(token),
            _ => request,
        };
        let response = request.send().await?;
        if response.status().is_success() {
            return Ok(response);
        }
        let status = response.status().as_u16();
        let body: ErrorBody = response.json().await.map_err(|_| SdkError::Edge { status })?;
        Err(SdkError::Relay { status, code: body.error, message: body.message })
    }

    async fn get<R: DeserializeOwned>(&self, path: &str) -> Result<R, SdkError> {
        Ok(self.checked(self.http.get(self.url(path)), false).await?.json().await?)
    }

    /// Posts a body that carries its own authority, or none.
    async fn post<B: Serialize, R: DeserializeOwned>(&self, path: &str, body: &B) -> Result<R, SdkError> {
        Ok(self.checked(self.http.post(self.url(path)).json(body), false).await?.json().await?)
    }

    /// Posts with the device token.
    async fn post_as_device<B: Serialize, R: DeserializeOwned>(&self, path: &str, body: &B) -> Result<R, SdkError> {
        Ok(self.checked(self.device_http.post(self.url(path)).json(body), true).await?.json().await?)
    }

    pub async fn info(&self) -> Result<RelayInfo, SdkError> {
        self.get("/relay").await
    }

    pub async fn register(&self, body: &RegisterDevice) -> Result<DeviceRegistered, SdkError> {
        self.post("/devices", body).await
    }

    pub async fn certificate(&self) -> Result<buccanet_protocol::certificate::DeviceCertificate, SdkError> {
        Ok(self.checked(self.device_http.get(self.url("/devices/me/certificate")), true).await?.json().await?)
    }

    pub async fn credential(&self, body: &IssueCredential) -> Result<CredentialIssued, SdkError> {
        self.post_as_device("/credentials", body).await
    }

    /// Asks the relay to delete what it holds under this device; its token stops working.
    pub async fn delete_device(&self) -> Result<(), SdkError> {
        self.checked(self.device_http.post(self.url("/devices/me/delete")), true).await.map(|_| ())
    }

    pub async fn file_report(&self, body: &FileReport) -> Result<ReportFiled, SdkError> {
        self.post_as_device("/reports", body).await
    }

    pub async fn create_room(&self, body: &CreateRoom) -> Result<RoomCreated, SdkError> {
        self.post("/rooms", body).await
    }

    pub async fn room(&self, room_id: &str, access: &Access) -> Result<RoomView, SdkError> {
        self.post(&format!("/rooms/{room_id}/view"), access).await
    }

    /// Posts a sealed signal; the relay answers with no body.
    pub async fn post_signal(&self, body: &PostSignal) -> Result<(), SdkError> {
        self.post_empty("/signals", body).await
    }

    /// Posts a body that the relay answers with no body, without the device token.
    async fn post_empty<B: Serialize>(&self, path: &str, body: &B) -> Result<(), SdkError> {
        self.checked(self.http.post(self.url(path)).json(body), false).await.map(|_| ())
    }

    pub async fn create_mailbox(&self, body: &CreateMailbox) -> Result<(), SdkError> {
        self.post_empty("/mailboxes", body).await
    }

    pub async fn post_letter(&self, body: &PostLetter) -> Result<(), SdkError> {
        self.post_empty("/letters", body).await
    }

    pub async fn delete_letters(&self, body: &DeleteLetters) -> Result<(), SdkError> {
        self.post_empty("/letters/delete", body).await
    }

    pub async fn delete_mailbox(&self, body: &WatchMailbox) -> Result<(), SdkError> {
        self.post_empty("/mailboxes/delete", body).await
    }

    /// The letters waiting in a mailbox, read by its owner without a stream.
    pub async fn waiting_letters(&self, body: &WatchMailbox) -> Result<WaitingLetters, SdkError> {
        self.post("/mailboxes/letters", body).await
    }

    pub async fn register_room_wake(&self, body: &RegisterRoomWake) -> Result<(), SdkError> {
        self.post_empty("/wakes/room", body).await
    }

    pub async fn register_mailbox_wake(&self, body: &RegisterMailboxWake) -> Result<(), SdkError> {
        self.post_empty("/wakes/mailbox", body).await
    }

    pub async fn delete_wake(&self, body: &DeleteWake) -> Result<(), SdkError> {
        self.post_empty("/wakes/delete", body).await
    }

    pub async fn create_handle(&self, body: &CreateHandle) -> Result<HandleCreated, SdkError> {
        self.post("/handles", body).await
    }

    pub async fn claim_handle(&self, body: &ClaimHandle) -> Result<HandleClaimed, SdkError> {
        self.post("/handles/claim", body).await
    }

    pub async fn post_message(&self, room_id: &str, body: &PostMessage) -> Result<Accepted, SdkError> {
        self.post(&format!("/rooms/{room_id}/messages"), body).await
    }

    pub async fn sync(&self, body: &Sync) -> Result<SyncPage, SdkError> {
        self.post("/sync", body).await
    }

    pub async fn create_invite(&self, room_id: &str, access: &Access) -> Result<InviteCreated, SdkError> {
        self.post(&format!("/rooms/{room_id}/invites"), access).await
    }

    /// Sends a signed admin request and reads its answer.
    pub async fn admin<R: DeserializeOwned>(&self, room_id: &str, signed: &Signed) -> Result<R, SdkError> {
        self.post(&format!("/rooms/{room_id}/admin"), signed).await
    }

    pub async fn preview(&self, token: &str) -> Result<InvitePreview, SdkError> {
        self.get(&format!("/invites/{token}")).await
    }

    pub async fn request_join(&self, token: &str, body: &RequestJoin) -> Result<JoinRequested, SdkError> {
        self.post(&format!("/invites/{token}/requests"), body).await
    }

    pub async fn listing(&self, slug: &str) -> Result<ListingView, SdkError> {
        self.get(&format!("/listings/{slug}")).await
    }

    pub async fn request_listing_join(&self, slug: &str, body: &RequestJoin) -> Result<JoinRequested, SdkError> {
        self.post(&format!("/listings/{slug}/requests"), body).await
    }

    pub async fn request_status(&self, request_id: &str, secret: &[u8]) -> Result<RequestStatus, SdkError> {
        self.post(&format!("/requests/{request_id}"), &RequestSecret { secret: secret.to_vec() }).await
    }

    /// Opens a live stream following `subscribe`.
    pub async fn stream(&self, subscribe: &Subscribe) -> Result<Response, SdkError> {
        let request = self.device_http.post(self.url("/stream")).header("accept", "text/event-stream").json(subscribe);
        self.checked(request, true).await
    }

    /// Adds rooms or requests to an open stream.
    pub async fn subscribe(&self, stream_id: &str, subscribe: &Subscribe) -> Result<(), SdkError> {
        let request = self.device_http.post(self.url(&format!("/stream/{stream_id}/subscribe"))).json(subscribe);
        self.checked(request, true).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::{check_invite_relay, check_relay_url};

    #[test]
    fn plain_http_only_reaches_local_relays() {
        assert!(check_relay_url("https://app.buccanet.com").is_ok());
        assert!(check_relay_url("http://127.0.0.1:8758").is_ok());
        assert!(check_relay_url("http://10.0.2.2:8758").is_ok());
        assert!(check_relay_url("http://localhost:8758").is_ok());
        assert!(check_relay_url("http://app:8758").is_ok());
        assert!(check_relay_url("http://relay.example.com").is_err());
        assert!(check_relay_url("ftp://127.0.0.1").is_err());
    }

    #[test]
    fn an_invite_link_names_an_https_relay_or_one_on_this_machine() {
        assert!(check_invite_relay("https://app.buccanet.com").is_ok());
        assert!(check_invite_relay("http://localhost:8759").is_ok());
        assert!(check_invite_relay("http://127.0.0.1:8759").is_ok());
        assert!(check_invite_relay("http://[::1]:8759").is_ok());
        assert!(check_invite_relay("http://app:8758").is_err());
        assert!(check_invite_relay("http://10.0.2.2:8758").is_err());
        assert!(check_invite_relay("http://relay.example.com").is_err());
    }
}
