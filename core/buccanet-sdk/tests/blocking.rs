//! Blocking and unblocking a person between devices on a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test blocking -- --ignored`.

mod common;

use std::time::Duration;

use buccanet_sdk::{Client, ClientEvent, DeviceKind, GroupDraft, RoomPolicy, SettingsEdit};

use common::{device, first, running, within};

/// `adder` adds the person of `added` by a friend name it leaves; returns that person's id.
async fn befriend(adder: &Client, added: &Client) -> String {
    let handle = added.create_handle().await.unwrap();
    let contacts = adder.claim_handle(&handle.name).await.unwrap();
    contacts.into_iter().find(|contact| contact.name == added.name()).expect("the claim adds the person").person_id
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_blocked_persons_invitation_is_refused_and_the_one_after_the_unblock_arrives() {
    let ((ada, mut ada_events), (bob, _bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let bob_id = befriend(&ada, &bob).await;
    let ada_id = befriend(&bob, &ada).await;
    let (ada_run, bob_run) = (running(&ada), running(&bob));

    let contacts = ada.block(&bob_id).await.unwrap();
    assert!(contacts.is_empty(), "a blocked person is no contact: {contacts:?}");
    let blocked = ada.blocked().await;
    assert_eq!(blocked.iter().map(|contact| (contact.person_id.as_str(), contact.blocked)).collect::<Vec<_>>(), [(bob_id.as_str(), true)]);

    let refused = bob.open_direct(&ada_id).await.unwrap();
    let arrived = within(&mut ada_events, Duration::from_secs(5), |event| match event {
        ClientEvent::Invited { invitation } => Some(invitation.room_id),
        ClientEvent::JoinedRoom { room } => Some(room.room_id),
        _ => None,
    })
    .await;
    assert_eq!(arrived, None, "the invitation of a blocked person is dropped");
    assert!(ada.invitations().await.is_empty());

    let contacts = ada.unblock(&bob_id).await.unwrap();
    assert_eq!(
        contacts.iter().map(|contact| contact.person_id.as_str()).collect::<Vec<_>>(),
        [bob_id.as_str()],
        "Bob was a contact, so he is one again"
    );
    assert!(ada.blocked().await.is_empty());
    assert!(ada.unblock(&bob_id).await.is_err(), "a person not blocked cannot be unblocked");

    // A contact's invitation is taken at once, with no answer to give.
    let group = bob.create_room(Some("After".into()), RoomPolicy { approval: true, ..RoomPolicy::default() }).await.unwrap();
    bob.invite_contacts(&group.room_id, std::slice::from_ref(&ada_id)).await.unwrap();
    let joined = first(&mut ada_events, |event| match event {
        ClientEvent::JoinedRoom { room } => Some(room.room_id),
        ClientEvent::Invited { invitation } => panic!("Bob's invitation waits for an answer: {invitation:?}"),
        _ => None,
    })
    .await;
    assert_eq!(joined, group.room_id);
    assert!(ada.rooms().await.iter().all(|room| room.room_id != refused.room_id), "the refused invitation stays refused");
    ada_run.abort();
    bob_run.abort();
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_group_made_in_one_go_reaches_its_persons_with_its_name_description_and_settings() {
    let ((ada, _ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let bob_id = befriend(&ada, &bob).await;
    befriend(&bob, &ada).await;
    let (ada_run, bob_run) = (running(&ada), running(&bob));

    assert!(ada.contacts().await.iter().all(|contact| contact.invitable), "a contact with a mailbox can be invited");
    let unknown = GroupDraft { title: "Crew".into(), persons: vec!["nobody".into()], ..GroupDraft::default() };
    assert!(ada.create_group(unknown).await.is_err(), "a person this device never met is refused");
    assert!(ada.rooms().await.is_empty(), "and no room is left behind");

    let draft = GroupDraft {
        title: "Release crew".into(),
        description: Some("Ship 2.0 together".into()),
        settings: SettingsEdit { disappearing_secs: Some(86_400), ..SettingsEdit::default() },
        persons: vec![bob_id],
        ..GroupDraft::default()
    };
    let group = ada.create_group(draft).await.unwrap();
    assert_eq!((group.description.as_deref(), group.disappearing_secs), (Some("Ship 2.0 together"), 86_400));
    let joined = first(&mut bob_events, |event| match event {
        ClientEvent::JoinedRoom { room } => Some(room),
        _ => None,
    })
    .await;
    assert_eq!(joined.room_id, group.room_id);
    assert_eq!(joined.title.as_deref(), Some("Release crew"), "the room has its name from the moment of joining");
    // The admin's device lets Bob in, then shares the room's name, description and settings.
    let seen = first(&mut bob_events, |event| match event {
        ClientEvent::RoomUpdated { room } if room.room_id == group.room_id && room.description.is_some() => Some(room),
        _ => None,
    })
    .await;
    assert_eq!(seen.title.as_deref(), Some("Release crew"));
    let members = ada.room(&group.room_id).await.unwrap().members;
    assert!(
        members.iter().any(|member| member.name == "Bob" && member.invitable),
        "a member with a mailbox can be picked for the next group"
    );
    assert!(members.iter().all(|member| !(member.own && member.invitable)), "the person never picks itself");
    assert_eq!((seen.description.as_deref(), seen.disappearing_secs), (Some("Ship 2.0 together"), 86_400));
    ada_run.abort();
    bob_run.abort();
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_direct_chat_with_someone_who_is_not_a_contact_says_so_until_they_are_added() {
    let ((ada, mut ada_events), (cy, mut cy_events)) = (device("Ada", DeviceKind::Human).await, device("Cy", DeviceKind::Human).await);
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = cy.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    let (_ada_run, _cy_run) = (running(&ada), running(&cy));
    // Ada's card reaches Cy with her mailbox once her device has opened one.
    let ada_person = first(&mut cy_events, |event| match event {
        ClientEvent::RoomUpdated { room } => {
            room.members.into_iter().find(|member| member.name == "Ada" && member.invitable).and_then(|member| member.person_id)
        }
        _ => None,
    })
    .await;
    cy.open_direct(&ada_person).await.unwrap();

    let letter = first(&mut ada_events, |event| match event {
        ClientEvent::Invited { invitation } => Some(invitation.letter_id),
        _ => None,
    })
    .await;
    ada.accept_invitation(&letter).await.unwrap();
    let direct = first(&mut ada_events, |event| match event {
        ClientEvent::RoomUpdated { room } if room.peer.is_some() && room.stranger => Some(room.room_id),
        _ => None,
    })
    .await;
    befriend(&ada, &cy).await;
    first(&mut ada_events, |event| match event {
        ClientEvent::RoomUpdated { room } if room.room_id == direct && !room.stranger => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_contact_shared_in_a_room_can_be_added_by_its_members() {
    let ((ada, _ada_events), (bob, mut bob_events), (cy, _cy_events)) =
        (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await, device("Cy", DeviceKind::Human).await);
    let cy_id = befriend(&ada, &cy).await;
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = bob.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    let (_ada_run, _bob_run) = (running(&ada), running(&bob));

    let shared = ada.queue_contact(&room, &cy_id).await.unwrap();
    let card = first(&mut bob_events, |event| match event {
        ClientEvent::Message { message } if message.id == shared.id => message.contact,
        _ => None,
    })
    .await;
    assert_eq!((card.person_id.as_str(), card.name.as_str()), (cy_id.as_str(), "Cy"), "the card names the person shared");
    let contacts = bob.add_shared_contact(&room, &shared.id).await.unwrap();
    assert!(contacts.iter().any(|contact| contact.person_id == cy_id), "Bob adds Cy from the card");
}
