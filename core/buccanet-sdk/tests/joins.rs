//! A device asks to join a room once, over a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test joins -- --ignored`.

mod common;

use buccanet_sdk::{ALREADY_MEMBER_CODE, Client, ClientEvent, DeviceKind, RoomPolicy};

use common::{device, device_at, events, first, relay, running};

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

/// The saved state of a device whose welcome of a new member was cut short in `room_id`.
fn welcome_cut_short(saved: &[u8], room_id: &str) -> Vec<u8> {
    let mut state: serde_json::Value = serde_json::from_slice(saved).unwrap();
    state["rooms"][room_id]["welcomeOwed"] = serde_json::Value::Bool(true);
    serde_json::to_vec(&state).unwrap()
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn an_admin_that_stopped_while_letting_someone_in_finishes_the_welcome_on_its_next_start() {
    let (((ada, _), ada_host), (eve, _eve_events)) =
        (device_at(&relay(), "Ada", DeviceKind::Human).await, device("Eve", DeviceKind::Human).await);
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = eve.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    let saved = welcome_cut_short(&ada_host.saved.lock().unwrap(), &room);
    drop(ada);

    let (host, mut restarted_events) = events();
    let ada = Client::restore(&saved, host.clone()).unwrap();
    let _run = running(&ada);
    first(&mut restarted_events, |event| matches!(event, ClientEvent::Connection { live: true }).then_some(())).await;
    let state: serde_json::Value = serde_json::from_slice(&host.saved.lock().unwrap()).unwrap();
    assert_eq!(state["rooms"][&room]["welcomeOwed"], serde_json::Value::Bool(false), "the welcome went out before the stream opened");
    eve.sync().await.unwrap();
    assert_eq!(eve.room(&room).await.unwrap().title.as_deref(), Some("Crew"));
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_link_shows_the_room_s_name_and_size_before_joining() {
    let ((ada, _ada_events), (bob, _bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = ada.create_room(Some("Launch crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let link = ada.create_invite(&room).await.unwrap();
    let preview = bob.preview_invite(&link).await.unwrap();
    assert_eq!(preview.title.as_deref(), Some("Launch crew"), "the name travels in the link, the relay never sees it");
    assert_eq!((preview.room_id, preview.member_count, preview.approval), (room.clone(), 1, true));
    let made = ada.invite_links(&room).await.unwrap();
    assert_eq!(made.iter().map(|known| known.link.clone()).collect::<Vec<_>>(), vec![link.clone()], "the admin sees the link it made");
    let spare = ada.create_invite(&room).await.unwrap();
    let spare_id = ada.invite_links(&room).await.unwrap().remove(0).invite_id;
    ada.revoke_invite(&room, &spare_id).await.unwrap();
    let gone = bob.preview_invite(&spare).await.unwrap_err();
    assert_eq!(gone.code(), Some(buccanet_sdk::INVITE_EXPIRED_CODE), "a revoked link says so by its code");
    let bare = link.split_once('.').map_or(link.as_str(), |(before, _)| before);
    assert_eq!(bob.preview_invite(bare).await.unwrap().title, None, "an older link without a name still previews");
    let pending = bob.join(&link).await.unwrap();
    let _ada_run = running(&ada);
    ada.approve(&room, &pending.request_id).await.unwrap();
    bob.sync().await.unwrap();
    assert_eq!(bob.room(&room).await.unwrap().title.as_deref(), Some("Launch crew"), "the joined room has the link's name at once");
    assert!(bob.preview_invite(&link).await.unwrap().joined, "a member opening the link again is told it is in already");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn people_joining_an_open_room_at_once_each_receive_its_name() {
    let (ada, _ada_events) = device("Ada", DeviceKind::Human).await;
    let room =
        ada.create_room(Some("Ten reactions".into()), RoomPolicy { approval: false, ..RoomPolicy::default() }).await.unwrap().room_id;
    let link = ada.create_invite(&room).await.unwrap();
    let _ada_run = running(&ada);
    let mut joiners = Vec::new();
    for n in 0..8 {
        joiners.push(device(&format!("Member {n}"), DeviceKind::Human).await);
    }
    let asks = joiners.iter().map(|(joiner, _)| joiner.join(&link));
    for asked in futures::future::join_all(asks).await {
        asked.unwrap();
    }
    let runs: Vec<_> = joiners.iter().map(|(joiner, _)| running(joiner)).collect();
    for (joiner, events) in &mut joiners {
        first(events, |event| match event {
            ClientEvent::RoomUpdated { room: info } | ClientEvent::JoinedRoom { room: info }
                if info.room_id == room && info.title.is_some() =>
            {
                Some(())
            }
            _ => None,
        })
        .await;
        assert_eq!(joiner.room(&room).await.unwrap().title.as_deref(), Some("Ten reactions"));
    }
    drop(runs);
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_device_needs_a_name_members_can_be_told() {
    let (host, _events) = events();
    let refused = Client::register(&relay(), "   ", DeviceKind::Human, host).await;
    assert!(refused.is_err(), "a blank name would make every member refuse the names an admin passes on");
}
