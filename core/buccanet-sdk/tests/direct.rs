//! Joining a direct chat on a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test direct -- --ignored`.

mod common;

use buccanet_sdk::{Client, ClientEvent, DeviceKind, RoomPolicy};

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

/// When the other person deletes a direct chat, the one who stays reads that they left, and
/// opening a chat with them again starts a fresh one, since nothing sent in the old one reaches them.
#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_direct_chat_the_other_person_left_says_so_and_a_new_one_starts() {
    let ((ada, mut ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let handle = ada.create_handle().await.unwrap();
    let ada_id = bob.claim_handle(&handle.name).await.unwrap().remove(0).person_id;
    let (_ada_run, _bob_run) = (running(&ada), running(&bob));
    let direct = bob.open_direct(&ada_id).await.unwrap().room_id;
    let invitation = first(&mut ada_events, |event| match event {
        ClientEvent::Invited { invitation } => Some(invitation),
        _ => None,
    })
    .await;
    ada.accept_invitation(&invitation.letter_id).await.unwrap();
    let ada_device = ada.device_id();
    first(&mut bob_events, |event| match event {
        ClientEvent::RoomUpdated { room } if room.room_id == direct => room.members.iter().any(|m| m.device_id == ada_device).then_some(()),
        _ => None,
    })
    .await;

    first(&mut ada_events, |event| match event {
        ClientEvent::JoinedRoom { room } if room.room_id == direct => Some(()),
        _ => None,
    })
    .await;
    ada.leave_room(&direct).await.unwrap();
    let left = first(&mut bob_events, |event| match event {
        ClientEvent::Message { message } if message.room_id == direct => message.system,
        _ => None,
    })
    .await;
    assert!(matches!(left, buccanet_sdk::SystemEvent::MemberLeft { ref name, .. } if name == "Ada"), "Bob reads that Ada left");
    assert!(bob.room(&direct).await.unwrap().peer_left);
    let fresh = bob.open_direct(&ada_id).await.unwrap();
    assert_ne!(fresh.room_id, direct, "a new chat starts");
    assert!(!fresh.peer_left);

    // Deleting a chat the other person never joined needs no other admin: it simply goes.
    bob.leave_room(&fresh.room_id).await.unwrap();
    assert!(bob.room(&fresh.room_id).await.is_err(), "the unanswered chat is gone");
    // Ada still holds that chat's invitation: accepting it says the room is gone, and it goes too.
    let stale = first(&mut ada_events, |event| match event {
        ClientEvent::Invited { invitation } if invitation.room_id == fresh.room_id => Some(invitation),
        _ => None,
    })
    .await;
    let refused = ada.accept_invitation(&stale.letter_id).await.unwrap_err();
    assert!(
        [buccanet_sdk::INVITE_EXPIRED_CODE, buccanet_sdk::NOT_FOUND_CODE].contains(&refused.code().unwrap_or_default()),
        "a given up chat cannot be joined: {refused}"
    );
    assert!(ada.invitations().await.iter().all(|held| held.letter_id != stale.letter_id), "the dead invitation leaves");
    bob.leave_room(&direct).await.unwrap();
    assert!(bob.rooms().await.iter().all(|room| room.room_id != direct), "and so is the one Ada left");
}

/// A person who accepted a stranger's chat and saw them leave can still start a new chat with
/// them: the card of the other person of a direct chat stays while the chat does.
#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_stranger_who_left_a_direct_chat_can_be_written_to_again() {
    let ((ada, mut ada_events), (bob, _bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let handle = ada.create_handle().await.unwrap();
    let ada_id = bob.claim_handle(&handle.name).await.unwrap().remove(0).person_id;
    let (_ada_run, _bob_run) = (running(&ada), running(&bob));
    let direct = bob.open_direct(&ada_id).await.unwrap().room_id;
    let invitation = first(&mut ada_events, |event| match event {
        ClientEvent::Invited { invitation } => Some(invitation),
        _ => None,
    })
    .await;
    ada.accept_invitation(&invitation.letter_id).await.unwrap();
    first(&mut ada_events, |event| match event {
        ClientEvent::JoinedRoom { room } if room.room_id == direct => Some(()),
        _ => None,
    })
    .await;
    assert!(ada.contacts().await.iter().all(|contact| contact.person_id != invitation.person_id), "Bob is no contact of Ada's");

    bob.leave_room(&direct).await.unwrap();
    first(&mut ada_events, |event| match event {
        ClientEvent::RoomUpdated { room } if room.room_id == direct => room.peer_left.then_some(()),
        _ => None,
    })
    .await;
    // The chat still opens on its history while the session runs.
    let page = tokio::time::timeout(std::time::Duration::from_secs(5), ada.messages_page(&direct, None, 50)).await;
    let page = page.expect("the history of a chat Bob left answers at once").unwrap();
    assert!(page.messages.iter().any(|m| m.system.is_some()), "and shows that Bob left");
    let lines = ada
        .messages(&direct, 0)
        .await
        .unwrap()
        .into_iter()
        .filter(|m| matches!(m.system, Some(buccanet_sdk::SystemEvent::MemberLeft { .. })));
    assert_eq!(lines.count(), 1, "the chat says once that Bob left");
    let fresh = ada.open_direct(&invitation.person_id).await.unwrap();
    assert_ne!(fresh.room_id, direct, "Ada starts a new chat with Bob");
}

/// A person who accepts two invitations at once, as a quick double tap does, asks to join both
/// rooms, and the inviter's device lets it into both.
#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn two_invitations_accepted_at_once_both_lead_into_their_rooms() {
    let ((ada, mut ada_events), (bob, _bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let handle = ada.create_handle().await.unwrap();
    let ada_id = bob.claim_handle(&handle.name).await.unwrap().remove(0).person_id;
    let (ada_run, bob_run) = (running(&ada), running(&bob));
    let mut rooms = Vec::new();
    for title in ["Board", "Crew"] {
        let room = bob.create_room(Some(title.into()), RoomPolicy::default()).await.unwrap().room_id;
        bob.invite_contacts(&room, std::slice::from_ref(&ada_id)).await.unwrap();
        rooms.push(room);
    }
    let mut letters = Vec::new();
    while letters.len() < rooms.len() {
        letters.push(
            first(&mut ada_events, |event| match event {
                ClientEvent::Invited { invitation } => Some(invitation.letter_id),
                _ => None,
            })
            .await,
        );
    }
    let (first_accept, second_accept) = tokio::join!(ada.accept_invitation(&letters[0]), ada.accept_invitation(&letters[1]));
    first_accept.expect("the first accept");
    second_accept.expect("the second accept");
    rooms.sort();
    let mut joined = Vec::new();
    while joined.len() < rooms.len() {
        joined.push(
            first(&mut ada_events, |event| match event {
                ClientEvent::JoinedRoom { room } => Some(room.room_id),
                _ => None,
            })
            .await,
        );
    }
    joined.sort();
    assert_eq!(joined, rooms, "Ada is in both rooms");
    ada_run.abort();
    bob_run.abort();
}

/// An invitation accepted while the network is down stays, so the person accepts it again once
/// the network is back.
#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn an_invitation_accepted_offline_stays_to_accept_again() {
    let watched = Watched::start().await;
    let (((ada, mut ada_events), _), (bob, _bob_events)) =
        (device_at(&watched.url, "Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let handle = ada.create_handle().await.unwrap();
    let ada_id = bob.claim_handle(&handle.name).await.unwrap().remove(0).person_id;
    let (ada_run, bob_run) = (running(&ada), running(&bob));
    let room = bob.create_room(Some("Board".into()), RoomPolicy::default()).await.unwrap().room_id;
    bob.invite_contacts(&room, std::slice::from_ref(&ada_id)).await.unwrap();
    let letter = first(&mut ada_events, |event| match event {
        ClientEvent::Invited { invitation } => Some(invitation.letter_id),
        _ => None,
    })
    .await;

    watched.cut();
    assert!(ada.accept_invitation(&letter).await.is_err(), "no relay, no join");
    assert!(ada.invitations().await.iter().any(|held| held.letter_id == letter), "the invitation waits to be accepted again");
    watched.restore();
    ada.accept_invitation(&letter).await.expect("accepted once the network is back");
    let joined = first(&mut ada_events, |event| match event {
        ClientEvent::JoinedRoom { room } => Some(room.room_id),
        _ => None,
    })
    .await;
    assert_eq!(joined, room);
    ada_run.abort();
    bob_run.abort();
}
