//! How a person organizes rooms on a real relay: settings shared by its devices, reading on one
//! device clearing the others, archives and search. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test organizing -- --ignored`.

mod common;

use buccanet_sdk::{Client, ClientEvent, DeviceKind, RoomInfo, RoomPolicy};
use futures::channel::mpsc::UnboundedReceiver;

use common::{device, first, running};

/// A laptop and a phone of one person, linked, both following their streams.
async fn linked() -> (Client, UnboundedReceiver<ClientEvent>, Client, UnboundedReceiver<ClientEvent>) {
    let ((laptop, mut laptop_events), (phone, mut phone_events)) =
        (device("Ada laptop", DeviceKind::Human).await, device("Ada phone", DeviceKind::Human).await);
    running(&laptop);
    running(&phone);
    let code = phone.join_as_device(&laptop.link_device().await.unwrap()).await.unwrap();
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
    (laptop, laptop_events, phone, phone_events)
}

/// A room the laptop made, which the phone and Bob joined.
async fn shared(laptop: &Client, phone: &Client, phone_events: &mut UnboundedReceiver<ClientEvent>, bob: &Client) -> String {
    let room = laptop.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    for joiner in [phone, bob] {
        let pending = joiner.join(&laptop.create_invite(&room).await.unwrap()).await.unwrap();
        laptop.approve(&room, &pending.request_id).await.unwrap();
    }
    first(phone_events, |event| matches!(event, ClientEvent::JoinedRoom { room: info } if info.room_id == room).then_some(())).await;
    bob.sync().await.unwrap();
    room
}

/// The next version of a room an event shows that `check` accepts.
async fn room_where(events: &mut UnboundedReceiver<ClientEvent>, room: &str, check: impl Fn(&RoomInfo) -> bool) -> RoomInfo {
    first(events, |event| match event {
        ClientEvent::RoomUpdated { room: info } if info.room_id == room && check(&info) => Some(info),
        _ => None,
    })
    .await
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn settings_and_reading_follow_the_person_across_its_devices() {
    let (laptop, mut laptop_events, phone, mut phone_events) = linked().await;
    let (bob, _bob_events) = device("Bob", DeviceKind::Human).await;
    let room = shared(&laptop, &phone, &mut phone_events, &bob).await;

    laptop.set_room_pinned(&room, true).await.unwrap();
    room_where(&mut phone_events, &room, |info| info.pinned_at_ms.is_some()).await;
    let list = laptop.create_list("Work").await.unwrap();
    laptop.set_room_lists(&room, vec![list.id.clone()]).await.unwrap();
    room_where(&mut phone_events, &room, |info| info.lists == [list.id.clone()]).await;
    assert_eq!(phone.lists().await[0].name, "Work");

    let sent = bob.send_text(&room, "Café at the école?").await.unwrap();
    first(&mut phone_events, |event| matches!(event, ClientEvent::Message { message } if message.id == sent.id).then_some(())).await;
    first(&mut laptop_events, |event| matches!(event, ClientEvent::Message { message } if message.id == sent.id).then_some(())).await;
    laptop.set_starred(&room, &sent.id, true).await.unwrap();
    first(&mut phone_events, |event| match event {
        ClientEvent::MessageUpdated { message } if message.id == sent.id && message.starred => Some(()),
        _ => None,
    })
    .await;

    assert_eq!(phone.room(&room).await.unwrap().unread, 1);
    laptop.mark_read(&room, sent.seq).await.unwrap();
    room_where(&mut phone_events, &room, |info| info.unread == 0).await;

    laptop.set_marked_unread(&room, true).await.unwrap();
    room_where(&mut phone_events, &room, |info| info.marked_unread).await;
    phone.mark_read(&room, sent.seq).await.unwrap();
    room_where(&mut laptop_events, &room, |info| !info.marked_unread).await;

    let results = phone.search("CAFE ECOLE").await;
    assert_eq!(results.messages.len(), 1, "search ignores case and accents and needs every word");
    assert_eq!(phone.search("crew").await.rooms[0].room_id, room);
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn an_archived_room_comes_back_with_a_message_unless_archives_stay() {
    let ((ada, mut ada_events), (bob, _bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = bob.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    bob.sync().await.unwrap();
    running(&ada);

    ada.set_archived(&room, true).await.unwrap();
    assert!(ada.room(&room).await.unwrap().archived);
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    bob.send_text(&room, "Still there?").await.unwrap();
    room_where(&mut ada_events, &room, |info| !info.archived).await;

    ada.set_keep_archived(true).await.unwrap();
    ada.set_archived(&room, true).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let again = bob.send_text(&room, "Hello?").await.unwrap();
    first(&mut ada_events, |event| matches!(event, ClientEvent::Message { message } if message.id == again.id).then_some(())).await;
    assert!(ada.room(&room).await.unwrap().archived, "archives stay archived when the person chose so");
    let near = ada.message_near(&room, 0).await.unwrap();
    assert!(near.is_some(), "a date before the first message jumps to the first one");
}
