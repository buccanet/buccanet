//! Joining a direct chat on a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test direct -- --ignored`.

mod common;

use buccanet_sdk::{Client, ClientEvent, DeviceKind};

use common::{Watched, device, device_at, first, running};

/// The device that let a person into a direct chat makes it an admin right after the Welcome.
/// The joiner introduces itself once that commit lands, so it never posts in the Welcome's
/// epoch, which the relay would refuse with 409 `stale_epoch`. Ada here takes the Welcome only
/// after Bob made her an admin, which made the refusal certain before the fix.
#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_person_let_into_a_direct_chat_sends_nothing_the_relay_refuses() {
    let watched = Watched::start().await;
    let (((ada, mut ada_events), ada_host), (bob, mut bob_events)) =
        (device_at(&watched.url, "Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let handle = ada.create_handle().await.unwrap();
    let ada_id = bob.claim_handle(&handle.name).await.unwrap().remove(0).person_id;
    let (ada_run, bob_run) = (running(&ada), running(&bob));

    let opened = bob.open_direct(&ada_id).await.unwrap();
    assert_eq!(opened.name().as_deref(), Some("Ada"), "the chat has the other person's name before she joins");
    let direct = opened.room_id;
    let invitation = first(&mut ada_events, |event| match event {
        ClientEvent::Invited { invitation } => Some(invitation),
        _ => None,
    })
    .await;
    ada.accept_invitation(&invitation.letter_id).await.unwrap();
    // Ada's device stops before the Welcome reaches it.
    ada_run.abort();
    let ada_device = ada.device_id();
    first(&mut bob_events, |event| match event {
        ClientEvent::RoomUpdated { room } if room.room_id == direct => {
            room.members.iter().any(|member| member.device_id == ada_device && member.admin).then_some(())
        }
        _ => None,
    })
    .await;

    let saved = ada_host.saved.lock().unwrap().clone();
    let (host, _ada_events) = common::events();
    let ada = Client::restore(&saved, host).unwrap();
    ada.sync().await.unwrap();
    let room = ada.room(&direct).await.unwrap();
    assert!(room.admin, "Ada reads the commit that made her an admin before she sends");
    ada.send_text(&direct, "Hi Bob").await.unwrap();
    let text = first(&mut bob_events, |event| match event {
        ClientEvent::Message { message } if message.room_id == direct => Some(message.text),
        _ => None,
    })
    .await;
    assert_eq!(text, "Hi Bob");
    assert_eq!(watched.conflicts(), 0, "the relay refused none of Ada's requests as conflicting");
    let page = bob.messages_page(&direct, None, 50).await.unwrap();
    assert!(page.messages.iter().all(|message| message.system.is_none()), "a direct chat shows no joins or admin changes");
    bob_run.abort();
}
