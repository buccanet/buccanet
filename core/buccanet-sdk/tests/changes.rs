//! Changes to messages on a real relay: edits, deletions, reactions, replies, pins and forwards,
//! between two persons and across a restart. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test changes -- --ignored`.

mod common;

use buccanet_sdk::{ChatMessage, Client, ClientEvent, DeviceKind, ReactionCount, RoomPolicy};
use futures::channel::mpsc::UnboundedReceiver;

use common::{device, device_at, events, first, running};

/// Bob in a room Ada created and administers, both following their streams.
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

/// The next version of message `id` an event shows that `check` accepts.
async fn updated(events: &mut UnboundedReceiver<ClientEvent>, id: &str, check: impl Fn(&ChatMessage) -> bool) -> ChatMessage {
    first(events, |event| match event {
        ClientEvent::MessageUpdated { message } | ClientEvent::Message { message } if message.id == id && check(&message) => Some(message),
        _ => None,
    })
    .await
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn an_author_edits_and_deletes_while_another_member_cannot() {
    let (ada, _ada_events, bob, mut bob_events, room) = crew().await;
    let sent = ada.send_text(&room, "Meet at 9").await.unwrap();
    updated(&mut bob_events, &sent.id, |_| true).await;

    assert!(!bob.message_actions(&room, &sent.id).await.unwrap().edit, "Bob may not edit Ada's text");
    assert!(bob.edit_message(&room, &sent.id, "Meet at 10").await.is_err());
    ada.edit_message(&room, &sent.id, "Meet at 9:30").await.unwrap();
    let edited = updated(&mut bob_events, &sent.id, |message| message.edited_at.is_some()).await;
    assert_eq!(edited.text, "Meet at 9:30");

    bob.react(&room, &sent.id, "👍").await.unwrap();
    ada.delete_for_everyone(&room, &sent.id).await.unwrap();
    let deleted = updated(&mut bob_events, &sent.id, |message| message.deleted).await;
    assert!(deleted.text.is_empty() && deleted.reactions.is_empty(), "a deleted message keeps nothing");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn reactions_count_once_per_person_and_converge() {
    let (ada, mut ada_events, bob, mut bob_events, room) = crew().await;
    let sent = ada.send_text(&room, "Ship it?").await.unwrap();
    updated(&mut bob_events, &sent.id, |_| true).await;

    let (mine, theirs) = futures::join!(ada.react(&room, &sent.id, "👍"), bob.react(&room, &sent.id, "👍"));
    assert_eq!(mine.unwrap().reactions, vec![ReactionCount { emoji: "👍".into(), count: 1, mine: true }], "shown at once");
    theirs.unwrap();
    let both = |message: &ChatMessage| message.reactions.iter().any(|count| count.emoji == "👍" && count.count == 2);
    updated(&mut ada_events, &sent.id, both).await;
    // Bob's reaction to Ada's text tells Ada, right after the count.
    first(&mut ada_events, |event| match event {
        ClientEvent::ReactionReceived { message_id, emoji, name, .. } if message_id == sent.id => {
            (emoji == "👍" && name == "Bob").then_some(())
        }
        _ => None,
    })
    .await;
    updated(&mut bob_events, &sent.id, both).await;

    bob.react(&room, &sent.id, "❤️").await.unwrap();
    let switched = updated(&mut ada_events, &sent.id, |message| message.reactions.len() == 2).await;
    assert_eq!(switched.reactions.iter().map(|count| (count.emoji.as_str(), count.count)).collect::<Vec<_>>(), [("👍", 1), ("❤️", 1)]);
    bob.react(&room, &sent.id, "").await.unwrap();
    updated(&mut ada_events, &sent.id, |message| message.reactions.len() == 1).await;
    let details = ada.reactions(&room, &sent.id).await.unwrap();
    assert_eq!((details.len(), details[0].own), (1, true));
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_reply_quotes_its_message_as_it_now_is_and_pins_belong_to_admins() {
    let (ada, mut ada_events, bob, mut bob_events, room) = crew().await;
    let question = ada.send_text(&room, "Which day suits everyone?").await.unwrap();
    updated(&mut bob_events, &question.id, |_| true).await;
    let answer = bob.queue_reply(&room, "Tuesday", &question.id).await.unwrap();
    let received = updated(&mut ada_events, &answer.id, |message| message.reply_to.is_some()).await;
    let quote = received.reply_to.unwrap();
    assert_eq!((quote.id.as_str(), quote.excerpt.as_str(), quote.available), (question.id.as_str(), "Which day suits everyone?", true));

    assert!(!bob.message_actions(&room, &question.id).await.unwrap().pin, "a member who is not an admin cannot pin");
    ada.pin_message(&room, &question.id, 24 * 3_600_000).await.unwrap();
    first(&mut bob_events, |event| match event {
        ClientEvent::RoomUpdated { room: info } if info.pinned.iter().any(|pin| pin.id == question.id) => Some(()),
        _ => None,
    })
    .await;

    ada.delete_for_everyone(&room, &question.id).await.unwrap();
    updated(&mut bob_events, &question.id, |message| message.deleted).await;
    // The reply is redrawn at once, without waiting for the room to be read again.
    updated(&mut bob_events, &answer.id, |message| message.reply_to.as_ref().is_some_and(|quote| quote.deleted)).await;
    let page = bob.messages_page(&room, None, 10).await.unwrap();
    let reply = page.messages.iter().find(|message| message.id == answer.id).unwrap();
    assert!(reply.reply_to.as_ref().unwrap().deleted, "the quote says its message was deleted");
    assert!(bob.room(&room).await.unwrap().pinned.is_empty(), "a deleted message is no longer pinned");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_reaction_made_offline_survives_a_restart_and_reaches_the_room() {
    let (((ada, _), ada_host), (bob, mut bob_events)) =
        (device_at(&common::relay(), "Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = bob.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    bob.sync().await.unwrap();
    let sent = bob.send_text(&room, "Done").await.unwrap();
    ada.sync().await.unwrap();
    running(&bob);

    let shown = ada.react(&room, &sent.id, "🎉").await.unwrap();
    assert!(shown.reactions[0].mine, "the reaction shows before it goes");
    let saved = ada_host.saved.lock().unwrap().clone();
    drop(ada);
    let (host, _events) = events();
    let ada = Client::restore(&saved, host).unwrap();
    running(&ada);
    updated(&mut bob_events, &sent.id, |message| message.reactions.iter().any(|count| count.emoji == "🎉")).await;

    ada.delete_for_me(&room, &sent.id).await.unwrap();
    assert!(ada.messages_page(&room, None, 10).await.unwrap().messages.iter().all(|message| message.id != sent.id));
    ada.undo_delete_for_me(&room, &sent.id).await.unwrap();
    assert!(ada.messages_page(&room, None, 10).await.unwrap().messages.iter().any(|message| message.id == sent.id));

    let other = ada.create_room(Some("Elsewhere".into()), RoomPolicy::default()).await.unwrap().room_id;
    let forwarded = ada.forward_message(&room, &sent.id, &[other]).await.unwrap();
    assert!(forwarded[0].forwarded && forwarded[0].text == "Done");
}
