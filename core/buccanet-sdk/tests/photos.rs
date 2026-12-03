//! Profile photos between devices on a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test photos -- --ignored`.

use std::sync::Arc;

use buccanet_sdk::{Client, ClientEvent, ClientHost, DeviceKind, RoomPolicy};

struct Quiet;

impl ClientHost for Quiet {
    fn on_event(&self, event: ClientEvent) {
        if let ClientEvent::Error { message } = event {
            eprintln!("event error: {message}");
        }
    }

    fn save_state(&self, _state: Vec<u8>) {}
}

fn relay() -> String {
    std::env::var("BUCCANET_TEST_RELAY").expect("BUCCANET_TEST_RELAY names a local relay")
}

async fn device(name: &str) -> Client {
    Client::register(&relay(), name, DeviceKind::Human, Arc::new(Quiet)).await.expect("the relay registers a device")
}

/// A PNG signature followed by a body, `len` bytes in all: the format check reads the first bytes.
fn png(len: usize, fill: u8) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.resize(len, fill);
    bytes
}

/// The joiner asks with the link, the admin lets it in, and the joiner reads the room.
async fn admit(admin: &Client, room_id: &str, joiner: &Client, link: &str) {
    let pending = joiner.join(link).await.expect("the join request is sent");
    admin.approve(room_id, &pending.request_id).await.expect("the admin approves");
    joiner.sync().await.expect("the joiner takes its Welcome");
    joiner.sync().await.expect("the joiner reads what the admin shared");
    admin.sync().await.expect("the admin reads the joiner's announcements");
}

async fn photo_of(viewer: &Client, room_id: &str, device_id: &str) -> Option<String> {
    let room = viewer.room(room_id).await.expect("the viewer holds the room");
    room.members.into_iter().find(|member| member.device_id == device_id).and_then(|member| member.photo)
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn members_see_photos_set_shared_on_welcome_and_removed() {
    let (ada, bob, cat) = (device("Ada").await, device("Bob").await, device("Cat").await);
    let policy = RoomPolicy { approval: true, ..RoomPolicy::default() };
    let room = ada.create_room(Some("Photos".into()), policy).await.unwrap().room_id;
    let link = ada.create_invite(&room).await.unwrap();
    admit(&ada, &room, &bob, &link).await;

    // The largest photo fits one relay message once padded.
    let image = png(buccanet_protocol::photo::PHOTO_MAX_BYTES, 1);
    let id = ada.set_photo(image.clone()).await.unwrap();
    assert_eq!(ada.own_photo().await.as_deref(), Some(id.as_str()));
    assert!(ada.set_photo(b"GIF89a".to_vec()).await.is_err(), "a GIF is refused");
    bob.sync().await.unwrap();
    assert_eq!(photo_of(&bob, &room, &ada.device_id()).await.as_deref(), Some(id.as_str()));
    assert_eq!(bob.photo(&id).await, Some(image.clone()));

    admit(&ada, &room, &cat, &link).await;
    assert_eq!(photo_of(&cat, &room, &ada.device_id()).await.as_deref(), Some(id.as_str()), "the welcome share carries it");
    assert_eq!(cat.photo(&id).await, Some(image));

    ada.remove_photo().await.unwrap();
    bob.sync().await.unwrap();
    cat.sync().await.unwrap();
    for viewer in [&bob, &cat] {
        assert_eq!(photo_of(viewer, &room, &ada.device_id()).await, None);
        assert_eq!(viewer.photo(&id).await, None);
    }
    assert_eq!(ada.own_photo().await, None);
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_linked_device_takes_the_photo_of_its_person() {
    let laptop = device("Ada laptop").await;
    let id = laptop.set_photo(png(20_000, 2)).await.unwrap();
    let link = laptop.link_device().await.unwrap();
    let devices = laptop.rooms().await.into_iter().find(|room| room.devices).expect("the devices room").room_id;
    let phone = device("Ada phone").await;
    admit(&laptop, &devices, &phone, &link).await;
    assert_eq!(phone.own_photo().await.as_deref(), Some(id.as_str()), "the phone takes the laptop's photo");
    assert_eq!(photo_of(&laptop, &devices, &phone.device_id()).await.as_deref(), Some(id.as_str()));

    let changed = phone.set_photo(png(30_000, 3)).await.unwrap();
    laptop.sync().await.unwrap();
    assert_eq!(laptop.own_photo().await.as_deref(), Some(changed.as_str()), "the laptop follows the phone");
    phone.sync().await.unwrap();
    assert_eq!(phone.own_photo().await.as_deref(), Some(changed.as_str()), "the exchange ends on one photo");

    laptop.remove_photo().await.unwrap();
    phone.sync().await.unwrap();
    assert_eq!(phone.own_photo().await, None, "a removal reaches the other device");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_removal_reaches_rooms_that_received_the_photo_on_a_welcome() {
    // The photo comes first: the devices room and the shared room see it only through the welcome share.
    let laptop = device("Ada laptop").await;
    let id = laptop.set_photo(png(10_000, 4)).await.unwrap();
    let link = laptop.link_device().await.unwrap();
    let devices = laptop.rooms().await.into_iter().find(|room| room.devices).expect("the devices room").room_id;
    let phone = device("Ada phone").await;
    admit(&laptop, &devices, &phone, &link).await;
    let policy = RoomPolicy { approval: true, ..RoomPolicy::default() };
    let shared = laptop.create_room(Some("Shared".into()), policy).await.unwrap().room_id;
    let invite = laptop.create_invite(&shared).await.unwrap();
    let bob = device("Bob").await;
    admit(&laptop, &shared, &bob, &invite).await;
    admit(&laptop, &shared, &phone, &invite).await;
    bob.sync().await.unwrap();
    assert_eq!(phone.own_photo().await.as_deref(), Some(id.as_str()));
    assert_eq!(photo_of(&bob, &shared, &laptop.device_id()).await.as_deref(), Some(id.as_str()));

    laptop.remove_photo().await.unwrap();
    phone.sync().await.unwrap();
    bob.sync().await.unwrap();
    assert_eq!(phone.own_photo().await, None, "the linked device drops the photo");
    for device_id in [laptop.device_id(), phone.device_id()] {
        assert_eq!(photo_of(&bob, &shared, &device_id).await, None, "the shared room shows no photo of either device");
    }
    assert_eq!(bob.photo(&id).await, None);
}
