//! What rooms hold beyond texts, on a real relay: settings only admins change, messages that
//! disappear, polls and events, what happened shown among the messages, safety numbers and
//! mentions of everyone. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test rooms -- --ignored`.

mod common;

use buccanet_sdk::{
    ChatMessage, Client, ClientEvent, DeviceKind, EventInfo, NotificationLevel, RoomPolicy, RsvpAnswer, SettingsEdit, SystemEvent,
};
use futures::channel::mpsc::UnboundedReceiver;

use common::{device, first, running};

async fn crew() -> (Client, UnboundedReceiver<ClientEvent>, Client, UnboundedReceiver<ClientEvent>, String) {
    let ((ada, ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = bob.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    running(&ada);
    running(&bob);
    first(&mut bob_events, |event| matches!(event, ClientEvent::JoinedRoom { .. }).then_some(())).await;
    (ada, ada_events, bob, bob_events, room)
}

async fn message_where(events: &mut UnboundedReceiver<ClientEvent>, check: impl Fn(&ChatMessage) -> bool) -> ChatMessage {
    first(events, |event| match event {
        ClientEvent::Message { message } | ClientEvent::MessageUpdated { message } | ClientEvent::Outgoing { message }
            if check(&message) =>
        {
            Some(message)
        }
        _ => None,
    })
    .await
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn admins_set_who_writes_and_how_long_messages_last() {
    let (ada, _ada_events, bob, mut bob_events, room) = crew().await;
    let edit = SettingsEdit { admins_only: Some(true), ..SettingsEdit::default() };
    ada.set_room_settings(&room, edit).await.unwrap();
    message_where(&mut bob_events, |message| message.system == Some(SystemEvent::AdminsOnly { on: true })).await;
    assert!(!bob.room(&room).await.unwrap().may_write);
    assert!(bob.queue_text(&room, "May I?").await.is_err(), "a member who is not an admin cannot write");

    let edit = SettingsEdit { admins_only: Some(false), disappearing_secs: Some(2), ..SettingsEdit::default() };
    ada.set_room_settings(&room, edit).await.unwrap();
    message_where(&mut bob_events, |message| message.system == Some(SystemEvent::Disappearing { secs: 2 })).await;
    let sent = ada.send_text(&room, "Gone soon").await.unwrap();
    let held = message_where(&mut bob_events, |message| message.id == sent.id).await;
    assert!(held.expires_at_ms.is_some(), "the message says when it disappears");
    first(&mut bob_events, |event| match event {
        ClientEvent::MessagesRemoved { ids, .. } if ids.contains(&sent.id) => Some(()),
        _ => None,
    })
    .await;
    assert!(bob.messages_page(&room, None, 50).await.unwrap().messages.iter().all(|message| message.id != sent.id));
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn polls_and_events_gather_one_answer_per_person() {
    let (ada, mut ada_events, bob, mut bob_events, room) = crew().await;
    let poll = ada.queue_poll(&room, "Which day?", vec!["Tuesday".into(), "Wednesday".into()], false).await.unwrap();
    message_where(&mut bob_events, |message| message.id == poll.id && message.poll.is_some()).await;
    bob.vote(&room, &poll.id, vec![1]).await.unwrap();
    let counted =
        message_where(&mut ada_events, |message| message.id == poll.id && message.poll.as_ref().is_some_and(|p| p.voters == 1)).await;
    let options = counted.poll.unwrap().options;
    assert_eq!((options[1].votes, options[1].voters.clone()), (1, vec!["Bob".to_string()]));
    assert!(bob.vote(&room, &poll.id, vec![0, 1]).await.is_err(), "a poll of one answer takes one");
    ada.close_poll(&room, &poll.id).await.unwrap();
    message_where(&mut bob_events, |message| message.id == poll.id && message.poll.as_ref().is_some_and(|p| p.closed)).await;
    assert!(bob.vote(&room, &poll.id, vec![0]).await.is_err(), "a closed poll takes no answer");

    let deadline = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 + 3_000;
    let timed = ada.queue_poll_closing(&room, "Lunch?", vec!["Yes".into(), "No".into()], false, Some(deadline)).await.unwrap();
    message_where(&mut bob_events, |message| message.id == timed.id).await;
    bob.vote(&room, &timed.id, vec![0]).await.unwrap();
    ada.edit_poll(&room, &timed.id, "Lunch at noon?").await.unwrap();
    let edited = message_where(&mut bob_events, |message| {
        message.id == timed.id && message.poll.as_ref().is_some_and(|p| p.question == "Lunch at noon?")
    })
    .await;
    let poll_view = edited.poll.unwrap();
    assert!(edited.edited_at.is_some() && poll_view.options[0].votes == 1, "the question changes, marked edited, and the answer stays");
    tokio::time::sleep(std::time::Duration::from_millis(3_200)).await;
    let past = bob.messages(&room, 0).await.unwrap().into_iter().find(|message| message.id == timed.id).unwrap();
    assert!(past.poll.unwrap().closed, "the poll closes at its deadline");
    assert!(bob.vote(&room, &timed.id, vec![1]).await.is_err(), "and takes no answer after it");

    let info = EventInfo {
        title: "Release party".into(),
        starts_at: "2026-12-24T19:00:00Z".into(),
        ends_at: None,
        location: Some("Rooftop".into()),
        description: None,
        cancelled: false,
    };
    let event = ada.queue_event(&room, info).await.unwrap();
    message_where(&mut bob_events, |message| message.id == event.id).await;
    bob.rsvp(&room, &event.id, RsvpAnswer::Going).await.unwrap();
    let answered =
        message_where(&mut ada_events, |message| message.id == event.id && message.event.as_ref().is_some_and(|e| !e.going.is_empty()))
            .await;
    assert_eq!(answered.event.unwrap().going, vec!["Bob".to_string()]);
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn members_see_what_happened_compare_safety_numbers_and_hear_everyone_named() {
    let (ada, mut ada_events, bob, mut bob_events, room) = crew().await;
    ada.set_room_description(&room, "Weekly sync of the crew").await.unwrap();
    message_where(&mut bob_events, |message| message.system == Some(SystemEvent::DescriptionChanged)).await;
    assert_eq!(bob.room(&room).await.unwrap().description.as_deref(), Some("Weekly sync of the crew"));
    let photo = [&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..], &[7u8; 64]].concat();
    ada.set_room_photo(&room, photo.clone()).await.unwrap();
    ada.rename_room(&room, "Crew sync").await.unwrap();
    let title = SystemEvent::TitleChanged { title: "Crew sync".into() };
    for changed in [SystemEvent::DescriptionChanged, SystemEvent::PhotoChanged, title.clone()] {
        message_where(&mut ada_events, |message| message.system.as_ref() == Some(&changed)).await;
    }
    message_where(&mut bob_events, |message| message.system.as_ref() == Some(&title)).await;
    ada.sync().await.unwrap();
    let changes = [SystemEvent::DescriptionChanged, SystemEvent::PhotoChanged, title];
    let noted = ada
        .messages(&room, 0)
        .await
        .unwrap()
        .into_iter()
        .filter(|message| message.system.as_ref().is_some_and(|s| changes.contains(s)))
        .count();
    assert_eq!(noted, changes.len(), "the admin's own changes are noted once each");

    let (eve, _eve_events) = device("Eve", DeviceKind::Human).await;
    let pending = eve.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    eve.sync().await.unwrap();
    let seen = eve.room(&room).await.unwrap();
    assert_eq!(seen.description.as_deref(), Some("Weekly sync of the crew"), "a member joining later learns the description");
    assert_eq!(eve.room_photo(&room).await.unwrap(), Some(photo), "and the photo");
    message_where(
        &mut bob_events,
        |message| matches!(&message.system, Some(SystemEvent::MemberJoined { device_id, .. }) if *device_id == eve.device_id()),
    )
    .await;

    let (ada_side, bob_side) = (ada.safety_number(&bob.device_id()).await.unwrap(), bob.safety_number(&ada.device_id()).await.unwrap());
    assert_eq!(ada_side, bob_side, "both sides read the same number");
    ada.set_verified(&bob.device_id(), true).await.unwrap();
    assert!(ada.room(&room).await.unwrap().members.iter().any(|member| member.device_id == bob.device_id() && member.verified));

    bob.set_room_notifications(&room, NotificationLevel::Mentions).await.unwrap();
    let plain = ada.send_text(&room, "Lunch is ready").await.unwrap();
    let plain = message_where(&mut bob_events, |message| message.id == plain.id).await;
    assert!(!bob.notifies(&plain).await, "a room set to mentions stays quiet for other messages");
    let all = ada.send_text(&room, "@all the build is green, see https://buccanet.com").await.unwrap();
    let all = message_where(&mut bob_events, |message| message.id == all.id).await;
    assert!(all.mentions_all && bob.notifies(&all).await, "an admin naming everyone reaches a room set to mentions");
    let info = bob.room(&room).await.unwrap();
    assert_eq!((info.unread_mentions, info.first_unread_mention), (1, Some(all.id.clone())), "the mention waits to be jumped to");
    let preview = buccanet_sdk::LinkPreview {
        url: "https://buccanet.com".into(),
        title: Some("Buccanet".into()),
        description: Some("Chats where agents and people talk together".into()),
        thumbnail: Vec::new(),
    };
    let previewed = ada.queue_with_preview(&room, "Our site https://buccanet.com", None, preview.clone()).await.unwrap();
    let shown = message_where(&mut bob_events, |message| message.id == previewed.id).await;
    assert_eq!(shown.link_preview, Some(preview), "the preview the sender made reaches the room");
    let links = bob.shared_in_room(&room, buccanet_sdk::SharedKind::Links).await.unwrap();
    let found = bob.search_kind("site", buccanet_sdk::SharedKind::Links).await;
    assert_eq!(found.iter().map(|hit| hit.message.id.clone()).collect::<Vec<_>>(), vec![previewed.id.clone()], "a filter keeps the query");
    assert_eq!(bob.search_kind("", buccanet_sdk::SharedKind::Links).await.len(), 2, "an empty query lists every link");
    assert!(bob.search_kind("site", buccanet_sdk::SharedKind::Polls).await.is_empty(), "no poll says site");
    assert_eq!(
        links.iter().map(|message| message.id.clone()).collect::<Vec<_>>(),
        vec![previewed.id, all.id],
        "the room's links, newest first"
    );
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn groups_follow_their_category_unless_a_room_chose_its_own_level() {
    let (ada, _ada_events, bob, mut bob_events, room) = crew().await;
    let quiet = buccanet_sdk::NotificationDefaults { direct: NotificationLevel::Every, groups: NotificationLevel::Off, reactions: false };
    bob.set_notification_defaults(quiet).await.unwrap();
    let info = bob.room(&room).await.unwrap();
    assert_eq!((info.notifications, info.notifications_chosen), (NotificationLevel::Off, false), "a group follows the groups setting");
    let sent = ada.send_text(&room, "Anyone?").await.unwrap();
    let held = message_where(&mut bob_events, |message| message.id == sent.id).await;
    assert!(!bob.notifies(&held).await, "groups set to off stay quiet");

    bob.set_room_notifications(&room, NotificationLevel::Every).await.unwrap();
    assert!(bob.room(&room).await.unwrap().notifications_chosen, "the room's own choice wins");
    let again = ada.send_text(&room, "Now?").await.unwrap();
    let held = message_where(&mut bob_events, |message| message.id == again.id).await;
    assert!(bob.notifies(&held).await);

    bob.reset_room_notifications(&room).await.unwrap();
    let info = bob.room(&room).await.unwrap();
    assert_eq!((info.notifications, info.notifications_chosen), (NotificationLevel::Off, false), "and back to the category");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn an_admin_who_joined_later_changes_a_setting_and_every_member_sees_it() {
    let (ada, mut ada_events, bob, mut bob_events, room) = crew().await;
    ada.set_admin(&room, &bob.device_id(), true).await.unwrap();
    message_where(&mut bob_events, |message| matches!(&message.system, Some(SystemEvent::AdminAdded { .. }))).await;
    let edit = SettingsEdit { disappearing_secs: Some(86_400), ..SettingsEdit::default() };
    // A device made admin a moment ago waits until another admin's device confirms its key.
    match bob.set_room_settings(&room, edit).await {
        Ok(_) => {}
        Err(buccanet_sdk::SdkError::AdminPending) => {
            ada.sync().await.unwrap();
            bob.set_room_settings(&room, edit).await.unwrap();
        }
        Err(error) => panic!("{error}"),
    }
    let line = |message: &ChatMessage| message.system == Some(SystemEvent::Disappearing { secs: 86_400 });
    message_where(&mut ada_events, line).await;
    message_where(&mut bob_events, line).await;
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_settings_change_tells_the_admin_s_own_device_once_with_its_note() {
    let (ada, mut ada_events, _bob, _bob_events, room) = crew().await;
    let edit = SettingsEdit { disappearing_secs: Some(86_400), ..SettingsEdit::default() };
    ada.set_room_settings(&room, edit).await.unwrap();
    let mut seen = Vec::new();
    while let Some(event) = common::within(&mut ada_events, std::time::Duration::from_secs(3), Some).await {
        if let ClientEvent::Message { message } | ClientEvent::MessageUpdated { message } = event {
            seen.push((message.id.clone(), message.seq, message.system.clone(), message.text.clone()));
        }
    }
    let notes: Vec<_> = seen.iter().filter(|(_, _, system, _)| *system == Some(SystemEvent::Disappearing { secs: 86_400 })).collect();
    assert_eq!(notes.len(), 1, "the note comes once: {seen:?}");
    let seq = notes[0].1;
    assert!(seen.iter().all(|(_, at, system, _)| *at != seq || system.is_some()), "no bare message shares its seq: {seen:?}");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn the_only_admin_names_a_successor_who_acts_as_admin_once_they_left() {
    let (ada, _ada_events, bob, mut bob_events, room) = crew().await;
    let refused = ada.leave_room(&room).await.unwrap_err();
    assert_eq!(refused.code(), Some(buccanet_sdk::LAST_ADMIN_CODE));
    // A request waits, sealed to Ada's key, and her link stays out there.
    let link = ada.create_invite(&room).await.unwrap();
    let (cleo, _cleo_events) = device("Cleo", DeviceKind::Human).await;
    cleo.join(&link).await.unwrap();

    ada.leave_room_handing_over(&room, &bob.device_id()).await.unwrap();
    let ada_device = ada.device_id();
    first(&mut bob_events, |event| match event {
        ClientEvent::RoomUpdated { room: info } if info.room_id == room => {
            info.members.iter().all(|member| member.device_id != ada_device).then_some(())
        }
        _ => None,
    })
    .await;
    drop(ada);
    let edit = SettingsEdit { disappearing_secs: Some(86_400), ..SettingsEdit::default() };
    bob.set_room_settings(&room, edit).await.expect("Bob acts as admin with nobody left to confirm him");
    message_where(&mut bob_events, |message| message.system == Some(SystemEvent::Disappearing { secs: 86_400 })).await;

    // Bob opens the request sealed to Ada's key, and one that comes through her link later.
    let (dan, _dan_events) = device("Dan", DeviceKind::Human).await;
    dan.join(&link).await.unwrap();
    let mut asking = std::collections::BTreeSet::new();
    for _ in 0..50 {
        let waiting = bob.pending_requests(&room).await.unwrap();
        asking.extend(waiting.into_iter().map(|request| request.name));
        if asking.len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
    assert_eq!(asking.into_iter().collect::<Vec<_>>(), ["Cleo", "Dan"], "Bob opens both requests");
}

/// A group nobody else joined closes when its creator leaves: the request still waiting is
/// turned down and the link stops working, so nobody waits on a room no device tends.
#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_room_its_creator_leaves_alone_closes_and_turns_down_who_waits() {
    let ((ada, _ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = ada.create_room(Some("Solo".into()), RoomPolicy { approval: true, ..RoomPolicy::default() }).await.unwrap().room_id;
    let link = ada.create_invite(&room).await.unwrap();
    bob.join(&link).await.unwrap();
    ada.sync().await.unwrap();
    assert_eq!(ada.pending_requests(&room).await.unwrap().len(), 1, "Bob waits");
    let waiting = bob.waiting_joins().await;
    assert_eq!(
        waiting.iter().map(|join| join.room_id.as_str()).collect::<Vec<_>>(),
        [room.as_str()],
        "Bob's device lists its waiting request"
    );

    ada.leave_room(&room).await.unwrap();
    assert!(ada.room(&room).await.is_err(), "the room is gone from Ada's device");
    bob.sync().await.unwrap();
    common::first(&mut bob_events, |event| match event {
        buccanet_sdk::ClientEvent::JoinRejected { room_id, .. } if *room_id == room => Some(()),
        _ => None,
    })
    .await;
    assert!(bob.waiting_joins().await.is_empty(), "a turned down request no longer waits");
    let (carol, _carol_events) = device("Carol", DeviceKind::Human).await;
    let refused = carol.join(&link).await.unwrap_err();
    assert!(
        refused.code().is_some_and(|code| [buccanet_sdk::INVITE_EXPIRED_CODE, buccanet_sdk::NOT_FOUND_CODE].contains(&code)),
        "{refused}"
    );
}
