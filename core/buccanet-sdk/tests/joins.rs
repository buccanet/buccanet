//! A device asks to join a room once, over a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test joins -- --ignored`.

mod common;

use buccanet_sdk::{ALREADY_MEMBER_CODE, ClientEvent, DeviceKind, RoomPolicy};

use common::{device, first, running};

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_device_asks_to_join_a_room_once_and_never_once_it_is_in() {
    let ((ada, mut ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let (_ada_run, _bob_run) = (running(&ada), running(&bob));
    let room = ada.create_room(Some("Crew".into()), RoomPolicy { approval: true, ..RoomPolicy::default() }).await.unwrap().room_id;
    let link = ada.create_invite(&room).await.unwrap();

    let asked = bob.join(&link).await.unwrap();
    let again = bob.join(&link).await.unwrap();
    assert_eq!(again.request_id, asked.request_id, "a device that still waits keeps its request");
    let waiting = ada.pending_requests(&room).await.unwrap();
    assert_eq!(waiting.len(), 1, "Ada sees Bob once");

    ada.approve(&room, &asked.request_id).await.unwrap();
    first(&mut bob_events, |event| matches!(event, ClientEvent::JoinedRoom { room: info } if info.room_id == room).then_some(())).await;
    let closed = first(&mut ada_events, |event| match event {
        ClientEvent::JoinClosed { request_id, .. } => Some(request_id),
        _ => None,
    })
    .await;
    assert_eq!(closed, asked.request_id, "Ada's apps take the card down");

    let refused = bob.join(&link).await.unwrap_err();
    assert_eq!(refused.code(), Some(ALREADY_MEMBER_CODE), "a member asks nothing");
    assert!(ada.pending_requests(&room).await.unwrap().is_empty(), "nothing waits once Bob is in");
}
