//! Who sees a person's photo, on a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test audiences -- --ignored`.

mod common;

use buccanet_sdk::{Audience, Client, ClientEvent, DeviceKind, Privacy, RoomPolicy};
use futures::channel::mpsc::UnboundedReceiver;

use common::{device, first, running};

/// `adder` adds the person of `added` by a friend name it leaves; returns that person's id.
async fn befriend(adder: &Client, added: &Client) -> String {
    let handle = added.create_handle().await.unwrap();
    let contacts = adder.claim_handle(&handle.name).await.unwrap();
    contacts.into_iter().find(|contact| contact.name == added.name()).expect("the claim adds the person").person_id
}

/// A PNG signature followed by a body: the format check reads the first bytes.
fn png(fill: u8) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.resize(4_000, fill);
    bytes
}

/// Lets `joiner` into a room `admin` holds, before either follows its stream.
async fn admit(admin: &Client, room_id: &str, joiner: &Client) {
    let pending = joiner.join(&admin.create_invite(room_id).await.unwrap()).await.unwrap();
    admin.approve(room_id, &pending.request_id).await.unwrap();
}

/// Waits until `viewer`'s copy of a room shows `device`'s photo as `photo`.
async fn shows(events: &mut UnboundedReceiver<ClientEvent>, room_id: &str, device: &str, photo: Option<&str>) {
    first(events, |event| match event {
        ClientEvent::RoomUpdated { room } if room.room_id == room_id => {
            let member = room.members.iter().find(|member| member.device_id == device)?;
            (member.photo.as_deref() == photo).then_some(())
        }
        _ => None,
    })
    .await;
}

/// Reads `viewer`'s events up to the text `marker` in `room_id`, and fails on any that shows a
/// photo of `device`.
async fn never_shows(events: &mut UnboundedReceiver<ClientEvent>, room_id: &str, device: &str, marker: &str) {
    first(events, |event| match event {
        ClientEvent::RoomUpdated { room } => {
            let member = room.members.iter().find(|member| member.device_id == device);
            assert!(member.is_none_or(|member| member.photo.is_none()), "a member outside the audience sees the photo");
            None
        }
        ClientEvent::Message { message } if message.room_id == room_id && message.text == marker => Some(()),
        _ => None,
    })
    .await;
}

fn photo_for(audience: Audience) -> Privacy {
    Privacy { photo: audience, ..Privacy::default() }
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_photo_for_contacts_reaches_a_contact_everywhere_and_a_stranger_nowhere() {
    let ((ada, _ada_events), (bob, mut bob_events), (eve, mut eve_events)) =
        (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await, device("Eve", DeviceKind::Human).await);
    let bob_id = befriend(&ada, &bob).await;
    befriend(&bob, &ada).await;
    let policy = RoomPolicy { approval: true, ..RoomPolicy::default() };
    let group = ada.create_room(Some("Crew".into()), policy).await.unwrap().room_id;
    admit(&ada, &group, &bob).await;
    admit(&ada, &group, &eve).await;
    let (_ada_run, _bob_run, _eve_run) = (running(&ada), running(&bob), running(&eve));
    let direct = ada.open_direct(&bob_id).await.unwrap().room_id;
    first(&mut bob_events, |event| matches!(event, ClientEvent::JoinedRoom { room } if room.room_id == direct).then_some(())).await;

    ada.set_privacy(photo_for(Audience::Contacts)).await;
    let image = png(1);
    let id = ada.set_photo(image.clone()).await.unwrap();
    let ada_device = ada.device_id();
    shows(&mut bob_events, &group, &ada_device, Some(&id)).await;
    assert_eq!(bob.photo(&id).await, Some(image), "Bob, a contact, holds the image");
    let in_direct = bob.room(&direct).await.unwrap().members.into_iter().find(|member| member.device_id == ada_device);
    assert_eq!(in_direct.and_then(|member| member.photo).as_deref(), Some(id.as_str()));

    ada.send_text(&group, "After the photo").await.unwrap();
    never_shows(&mut eve_events, &group, &ada_device, "After the photo").await;
    assert_eq!(eve.photo(&id).await, None, "Eve, no contact, never receives the image");

    ada.set_privacy(photo_for(Audience::Nobody)).await;
    shows(&mut bob_events, &direct, &ada_device, None).await;
    assert_eq!(bob.photo(&id).await, None, "the restriction clears Bob's copy");
    assert_eq!(ada.own_photo().await.as_deref(), Some(id.as_str()), "Ada keeps her photo");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn an_admin_never_passes_a_photo_for_contacts_to_a_stranger_it_lets_in() {
    let ((ada, _ada_events), (bob, mut bob_events), (cat, mut cat_events)) =
        (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await, device("Cat", DeviceKind::Human).await);
    befriend(&ada, &bob).await;
    befriend(&bob, &ada).await;
    let policy = RoomPolicy { approval: true, ..RoomPolicy::default() };
    let group = bob.create_room(Some("Pair".into()), policy).await.unwrap().room_id;
    admit(&bob, &group, &ada).await;
    // Ada follows no stream: she reads the room only when the test says, so Bob's welcome to Cat
    // comes before anything Ada sends about Cat.
    ada.sync().await.unwrap();
    ada.sync().await.unwrap();
    let (_bob_run, _cat_run) = (running(&bob), running(&cat));

    ada.set_privacy(photo_for(Audience::Contacts)).await;
    let id = ada.set_photo(png(2)).await.unwrap();
    let ada_device = ada.device_id();
    shows(&mut bob_events, &group, &ada_device, Some(&id)).await;

    let pending = cat.join(&bob.create_invite(&group).await.unwrap()).await.unwrap();
    bob.approve(&group, &pending.request_id).await.unwrap();
    bob.send_text(&group, "Welcome Cat").await.unwrap();
    never_shows(&mut cat_events, &group, &ada_device, "Welcome Cat").await;
    assert_eq!(cat.photo(&id).await, None, "Bob's welcome leaves out a photo limited to Ada's contacts");

    // Ada now shares the room with a stranger: it gets the removal, which clears Bob's copy too.
    ada.sync().await.unwrap();
    shows(&mut bob_events, &group, &ada_device, None).await;
    assert_eq!(cat.photo(&id).await, None);
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn the_devices_of_a_person_share_its_audiences_and_its_photo() {
    let (laptop, _laptop_events) = device("Ada laptop", DeviceKind::Human).await;
    let narrow = Privacy { presence: Audience::Contacts, photo: Audience::Nobody, ..Privacy::default() };
    laptop.set_privacy(narrow).await;
    let id = laptop.set_photo(png(3)).await.unwrap();
    let link = laptop.link_device().await.unwrap();
    let devices = laptop.rooms().await.into_iter().find(|room| room.devices).expect("the devices room").room_id;
    let (phone, _phone_events) = device("Ada phone", DeviceKind::Human).await;
    let pending = phone.join(&link).await.unwrap();
    laptop.approve(&devices, &pending.request_id).await.unwrap();
    // The phone takes its Welcome and signs its roster link; the laptop hands over the person's
    // settings; the phone reads them.
    phone.sync().await.unwrap();
    phone.sync().await.unwrap();
    laptop.sync().await.unwrap();
    phone.sync().await.unwrap();
    let held = phone.privacy().await;
    assert_eq!((held.presence, held.photo), (Audience::Contacts, Audience::Nobody), "the phone takes the person's audiences");
    assert_eq!(phone.own_photo().await.as_deref(), Some(id.as_str()), "a photo for nobody still reaches the person's devices");

    phone.set_privacy(Privacy { share_read: false, ..photo_for(Audience::Contacts) }).await;
    laptop.sync().await.unwrap();
    let held = laptop.privacy().await;
    assert_eq!((held.presence, held.photo), (Audience::Everyone, Audience::Contacts), "the laptop follows the phone");
    assert!(held.share_read, "read positions stay a setting of each device");
}
