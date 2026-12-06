//! Deleting a device on a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test deletion -- --ignored`.

mod common;

use buccanet_protocol::api::codes;
use buccanet_sdk::{Client, ClientEvent, DeviceKind, RoomPolicy};
use futures::channel::mpsc::UnboundedReceiver;

use common::{device, device_at, first, relay, running};

/// The token a device saved, read from its state blob as the host keeps it.
fn token_of(saved: &[u8]) -> String {
    let state: serde_json::Value = serde_json::from_slice(saved).expect("the saved state is JSON");
    state["identity"]["token"].as_str().expect("the state holds the token").to_string()
}

/// The status and error code the relay answers to a request carrying `token`.
async fn with_token(path: &str, token: &str) -> (u16, String) {
    let response = reqwest::Client::new()
        .post(format!("{}/api/v2{path}", relay()))
        .header(buccanet_protocol::REVISION_HEADER, buccanet_protocol::REVISION)
        .bearer_auth(token)
        .json(&serde_json::json!({ "rooms": [], "requests": [] }))
        .send()
        .await
        .expect("the relay answers");
    let status = response.status().as_u16();
    let body: serde_json::Value = response.json().await.unwrap_or_default();
    (status, body["error"].as_str().unwrap_or_default().to_string())
}

/// Bob in a room Ada created, which Ada alone administers.
async fn shared_room(ada: &Client, bob: &Client) -> String {
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = bob.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    room
}

/// Waits until the room shows Bob as an admin and Ada gone.
async fn wait_for_takeover(events: &mut UnboundedReceiver<ClientEvent>, room: &str, bob: &str, ada: &str) {
    first(events, |event| match event {
        ClientEvent::RoomUpdated { room: info } if info.room_id == room => {
            let bob_admin = info.members.iter().any(|member| member.device_id == bob && member.admin);
            (bob_admin && info.members.iter().all(|member| member.device_id != ada)).then_some(())
        }
        _ => None,
    })
    .await;
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn the_last_device_of_a_person_leaves_its_rooms_and_the_relay_forgets_it() {
    let (((ada, _ada_events), ada_host), (bob, mut bob_events)) =
        (device_at(&relay(), "Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = shared_room(&ada, &bob).await;
    let ada_person = bob.claim_handle(&ada.create_handle().await.unwrap().name).await.unwrap()[0].person_id.clone();
    let live_name = ada.create_handle().await.unwrap().name;
    let token = token_of(&ada_host.saved.lock().unwrap());
    let bob_run = running(&bob);

    ada.delete_this_device().await.unwrap();
    assert!(ada.rooms().await.is_empty(), "the device forgets every room");
    wait_for_takeover(&mut bob_events, &room, &bob.device_id(), &ada.device_id()).await;

    assert_eq!(with_token("/stream", &token).await, (401, codes::DEVICE_UNKNOWN.to_string()), "the relay refuses the token");
    assert_eq!(with_token("/devices/me/delete", &token).await.0, 204, "deleting again succeeds");
    let claimed = bob.claim_handle(&live_name).await.unwrap_err();
    assert_eq!(claimed.relay_code(), Some(codes::HANDLE_UNKNOWN), "the friend name it left is gone");
    let direct = bob.open_direct(&ada_person).await.unwrap_err();
    assert_eq!(direct.relay_code(), Some(codes::NOT_FOUND), "the person's mailbox is gone: {direct}");
    bob_run.abort();
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_device_deleted_beside_another_leaves_its_person_working() {
    let ((laptop, mut laptop_events), (phone, mut phone_events)) =
        (device("Ada laptop", DeviceKind::Human).await, device("Ada phone", DeviceKind::Human).await);
    let (laptop_run, phone_run) = (running(&laptop), running(&phone));
    let link = laptop.link_device().await.unwrap();
    let code = phone.join_as_device(&link).await.unwrap();
    let request = first(&mut laptop_events, |event| match event {
        ClientEvent::JoinRequested { request } if request.code.as_deref() == Some(code.as_str()) => Some(request),
        _ => None,
    })
    .await;
    laptop.approve(&request.room_id, &request.request_id).await.unwrap();
    first(&mut phone_events, |event| match event {
        ClientEvent::DevicesUpdated { devices } => (devices.len() == 2).then_some(()),
        _ => None,
    })
    .await;

    phone.delete_this_device().await.unwrap();
    let devices = first(&mut laptop_events, |event| match event {
        ClientEvent::DevicesUpdated { devices } => (devices.len() == 1).then_some(devices),
        _ => None,
    })
    .await;
    assert_eq!(devices[0].device_id, laptop.device_id(), "the person keeps the laptop alone");
    let (bob, _bob_events) = device("Bob", DeviceKind::Human).await;
    let contacts = bob.claim_handle(&laptop.create_handle().await.unwrap().name).await.unwrap();
    assert_eq!(contacts[0].devices, [laptop.device_id()], "the person's card checks out and lists the laptop alone");
    laptop_run.abort();
    phone_run.abort();
}
