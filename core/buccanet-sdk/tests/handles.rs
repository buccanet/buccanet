//! One time friend names between devices on a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test handles -- --ignored`.

mod common;

use buccanet_protocol::api::codes;
use buccanet_sdk::{ClientEvent, DeviceKind};

use common::{device, first, running};

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_friend_name_adds_its_person_once_and_a_direct_chat_follows() {
    let ((ada, mut ada_events), (bob, _bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let handle = ada.create_handle().await.unwrap();
    assert!(handle.name.starts_with('@'), "{}", handle.name);
    assert!(handle.expires_at.ends_with('Z'), "{}", handle.expires_at);

    // Bob types the name the way a person would.
    let typed = handle.name.trim_start_matches('@').to_lowercase();
    let contacts = bob.claim_handle(&typed).await.unwrap();
    let [ada_contact] = contacts.as_slice() else { panic!("Bob has one contact: {contacts:?}") };
    assert_eq!(ada_contact.name, "Ada");

    let again = bob.claim_handle(&handle.name).await.unwrap_err();
    assert_eq!(again.relay_code(), Some(codes::HANDLE_UNKNOWN), "a friend name works once");
    assert!(bob.claim_handle("@notAName").await.is_err());

    let (ada_run, bob_run) = (running(&ada), running(&bob));
    let direct = bob.open_direct(&ada_contact.person_id).await.unwrap();
    let invitation = first(&mut ada_events, |event| match event {
        ClientEvent::Invited { invitation } => Some(invitation),
        _ => None,
    })
    .await;
    assert_eq!((invitation.room_id.as_str(), invitation.name.as_str()), (direct.room_id.as_str(), "Bob"));
    ada.accept_invitation(&invitation.letter_id).await.unwrap();
    let joined = first(&mut ada_events, |event| match event {
        ClientEvent::JoinedRoom { room } => Some(room),
        _ => None,
    })
    .await;
    assert_eq!(joined.room_id, direct.room_id);
    bob.send_text(&direct.room_id, "Hello Ada").await.unwrap();
    let text = first(&mut ada_events, |event| match event {
        ClientEvent::Message { message } if message.room_id == direct.room_id => Some(message.text),
        _ => None,
    })
    .await;
    assert_eq!(text, "Hello Ada");
    ada_run.abort();
    bob_run.abort();
}
