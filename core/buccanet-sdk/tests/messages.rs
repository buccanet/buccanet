//! Sending and receiving texts on a real relay: the outbox, ids, the person's own texts and the
//! ticks. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test messages -- --ignored`.

mod common;

use std::time::Duration;

use buccanet_sdk::{Client, ClientEvent, Delivery, DeviceKind, RoomPolicy};
use futures::channel::mpsc::UnboundedReceiver;

use common::{device, device_at, events, first, running, within};

/// Bob in a room Ada created.
async fn shared_room(ada: &Client, bob: &Client) -> String {
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = bob.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    room
}

/// The message of `id` once the outbox let it go.
async fn sent(events: &mut UnboundedReceiver<ClientEvent>, id: &str) -> buccanet_sdk::ChatMessage {
    first(events, |event| match event {
        ClientEvent::Outgoing { message } if message.id == id && message.delivery == Some(Delivery::Sent) => Some(message),
        _ => None,
    })
    .await
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_text_from_another_device_of_the_person_is_its_own() {
    let ((laptop, mut laptop_events), (phone, mut phone_events)) =
        (device("Ada laptop", DeviceKind::Human).await, device("Ada phone", DeviceKind::Human).await);
    let (laptop_run, phone_run) = (running(&laptop), running(&phone));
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

    phone.send_text(&request.room_id, "Written on the phone").await.unwrap();
    let message = first(&mut laptop_events, |event| match event {
        ClientEvent::Message { message } if message.text == "Written on the phone" => Some(message),
        _ => None,
    })
    .await;
    assert!(message.own, "the laptop shows the phone's text as the person's own");
    assert_eq!(laptop.room(&request.room_id).await.unwrap().unread, 0, "the person's own text is never unread");
    laptop_run.abort();
    phone_run.abort();
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_queued_text_shows_at_once_survives_a_restart_and_goes_out_under_its_id() {
    let (((ada, _), ada_host), (bob, mut bob_events)) =
        (device_at(&common::relay(), "Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = shared_room(&ada, &bob).await;
    let bob_run = running(&bob);

    let written = "Written offline,\n  indented as typed";
    let queued = ada.queue_text(&room, written).await.unwrap();
    assert_eq!((queued.seq, queued.delivery, queued.text.as_str()), (0, Some(Delivery::Pending), written), "the text goes as written");
    assert_eq!(ada.room(&room).await.unwrap().last_message.unwrap().id, queued.id, "the room list shows it at once");

    let saved = ada_host.saved.lock().unwrap().clone();
    drop(ada);
    let (host, mut ada_events) = events();
    let ada = Client::restore(&saved, host).unwrap();
    // The text, its place in the outbox and the room's preview are saved in one state, so no restart
    // shows one without the others (spec 287).
    assert_eq!(ada.outbox(&room).await.unwrap()[0].id, queued.id, "the outbox survives the restart");
    assert_eq!(ada.room(&room).await.unwrap().last_message.unwrap().id, queued.id, "the preview survives with it");
    let ada_run = running(&ada);

    let message = sent(&mut ada_events, &queued.id).await;
    assert!(message.seq > 0 && ada.outbox(&room).await.unwrap().is_empty());
    let received = first(&mut bob_events, |event| match event {
        ClientEvent::Message { message } if message.text == written => Some(message),
        _ => None,
    })
    .await;
    assert_eq!((received.id, received.seq), (queued.id, message.seq), "Bob knows the text by the id Ada drew");
    ada_run.abort();
    bob_run.abort();
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_text_shows_delivered_once_received_and_read_once_read() {
    let ((ada, mut ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = shared_room(&ada, &bob).await;
    let (ada_run, bob_run) = (running(&ada), running(&bob));

    let queued = ada.queue_text(&room, "Did you get this?").await.unwrap();
    let seq = sent(&mut ada_events, &queued.id).await.seq;
    first(&mut bob_events, |event| matches!(event, ClientEvent::Message { message } if message.seq == seq).then_some(())).await;
    first(&mut ada_events, |event| match event {
        ClientEvent::Delivery { room_id, delivered_seq, .. } if room_id == room && delivered_seq >= seq => Some(()),
        _ => None,
    })
    .await;
    let shown = ada.messages(&room, 0).await.unwrap().into_iter().find(|message| message.seq == seq).unwrap();
    assert_eq!(shown.delivery, Some(Delivery::Delivered));

    bob.mark_read(&room, seq).await.unwrap();
    first(&mut ada_events, |event| match event {
        ClientEvent::Delivery { room_id, read_seq, .. } if room_id == room && read_seq >= seq => Some(()),
        _ => None,
    })
    .await;
    let shown = ada.messages(&room, 0).await.unwrap().into_iter().find(|message| message.seq == seq).unwrap();
    assert_eq!(shown.delivery, Some(Delivery::Read));
    let receipt = ada.receipts(&room, &queued.id).await.unwrap().remove(0);
    let (received_at, read_at) = (receipt.received_at_ms.expect("when it was delivered"), receipt.read_at_ms.expect("when it was read"));
    assert!(receipt.read && received_at <= read_at, "message info says when Bob received it and read it");
    ada_run.abort();
    bob_run.abort();
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_reply_tells_at_once_that_what_came_before_was_read() {
    let ((ada, mut ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = shared_room(&ada, &bob).await;
    let (ada_run, bob_run) = (running(&ada), running(&bob));

    let queued = ada.queue_text(&room, "Are you there?").await.unwrap();
    let seq = sent(&mut ada_events, &queued.id).await.seq;
    first(&mut bob_events, |event| matches!(event, ClientEvent::Message { message } if message.seq == seq).then_some(())).await;
    let reply = bob.queue_text(&room, "Yes, here").await.unwrap();
    sent(&mut bob_events, &reply.id).await;
    let read = within(&mut ada_events, Duration::from_secs(3), |event| match event {
        ClientEvent::Delivery { room_id, read_seq, .. } if room_id == room && read_seq >= seq => Some(()),
        _ => None,
    })
    .await;
    assert!(read.is_some(), "Ada sees her text read as soon as Bob answers, without waiting for his next presence");
    ada_run.abort();
    bob_run.abort();
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_type_from_a_later_version_shows_its_fallback_and_the_room_goes_on() {
    let ((ada, _ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = shared_room(&ada, &bob).await;
    let bob_run = running(&bob);

    assert!(ada.send_unknown_type(&room, "text", "posing as a text").await.is_err(), "a known type is refused");
    let seq = ada.send_unknown_type(&room, "sticker", "A sticker of a cat").await.unwrap();
    let shown = first(&mut bob_events, |event| match event {
        ClientEvent::Message { message } if message.seq == seq => Some(message),
        _ => None,
    })
    .await;
    assert!(shown.unsupported && shown.text == "A sticker of a cat", "Bob reads the fallback, marked as unsupported");
    let after = ada.send_text(&room, "Still here").await.unwrap();
    first(&mut bob_events, |event| matches!(event, ClientEvent::Message { message } if message.seq == after.seq).then_some(())).await;
    bob_run.abort();
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_draft_survives_a_restart_and_history_comes_a_page_at_a_time() {
    let (((ada, _), ada_host), (bob, _bob_events)) =
        (device_at(&common::relay(), "Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = shared_room(&ada, &bob).await;
    bob.sync().await.unwrap();
    let arrival = bob.messages(&room, 0).await.unwrap().into_iter().find_map(|message| message.system);
    let me = bob.device_id();
    assert!(
        matches!(arrival, Some(buccanet_sdk::SystemEvent::MemberJoined { device_id, .. }) if device_id == me),
        "the joiner's timeline opens with its own arrival"
    );
    for n in 1..=5 {
        bob.send_text(&room, &format!("Line {n}")).await.unwrap();
    }
    ada.sync().await.unwrap();
    let answered = ada.messages(&room, 0).await.unwrap().into_iter().find(|m| m.text == "Line 3").unwrap();
    ada.set_draft(&room, "Half written,\n  with a second line", Some(&answered.id)).await.unwrap();

    let saved = ada_host.saved.lock().unwrap().clone();
    drop(ada);
    let (host, _ada_events) = events();
    let ada = Client::restore(&saved, host).unwrap();
    let info = ada.room(&room).await.unwrap();
    assert_eq!(info.draft.as_deref(), Some("Half written,\n  with a second line"), "the draft comes back as written");
    let reply = info.draft_reply.expect("the reply comes back with the draft");
    assert_eq!((reply.id.as_str(), reply.excerpt.as_str(), reply.available, reply.own), (answered.id.as_str(), "Line 3", true, false));

    // What happened to the room shows among the messages: Bob joining comes first.
    let texts =
        |page: &buccanet_sdk::MessagePage| page.messages.iter().filter(|m| m.system.is_none()).map(|m| m.text.clone()).collect::<Vec<_>>();
    let newest = ada.messages_page(&room, None, 2).await.unwrap();
    assert_eq!(texts(&newest), ["Line 4", "Line 5"]);
    assert!(newest.more_before);
    let older = ada.messages_page(&room, Some(newest.messages[0].seq), 10).await.unwrap();
    assert_eq!(texts(&older), ["Line 1", "Line 2", "Line 3"]);
    assert!(older.messages[0].system.is_some() && !older.more_before, "Bob's arrival opens the history");
    let around = ada.message_window(&room, &older.messages[2].id, 1).await.unwrap().unwrap();
    assert_eq!(around.messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["Line 1", "Line 2", "Line 3"]);

    bob.delete_for_everyone(&room, &answered.id).await.unwrap();
    bob.flush_outbox().await;
    ada.sync().await.unwrap();
    ada.set_draft(&room, "Still writing", Some(&answered.id)).await.unwrap();
    let gone = ada.room(&room).await.unwrap().draft_reply.expect("a reply kept once stays after its message is deleted");
    assert!(gone.deleted, "and says its message was deleted");
    ada.queue_text(&room, "Sent at last").await.unwrap();
    let sent = ada.room(&room).await.unwrap();
    assert_eq!((sent.draft, sent.draft_reply), (None, None), "sending clears the draft and its reply");
    let mine = ada.send_text(&room, "Mine").await.unwrap();
    ada.set_draft(&room, " ", Some(&mine.id)).await.unwrap();
    let kept = ada.room(&room).await.unwrap();
    assert!(
        kept.draft.is_none() && kept.draft_reply.is_some_and(|quote| quote.own),
        "a reply alone is kept, and says it answers the person's own message"
    );
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn texts_written_while_the_network_is_down_go_out_in_order_once_it_is_back() {
    let watched = common::Watched::start().await;
    let (((ada, mut ada_events), _), (bob, mut bob_events)) =
        (device_at(&watched.url, "Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = shared_room(&ada, &bob).await;
    running(&ada);
    running(&bob);
    first(&mut ada_events, |event| matches!(event, ClientEvent::Connection { live: true }).then_some(())).await;

    watched.cut();
    first(&mut ada_events, |event| matches!(event, ClientEvent::Connection { live: false }).then_some(())).await;
    let mut queued = Vec::new();
    for n in 1..=3 {
        queued.push(ada.queue_text(&room, &format!("Offline {n}")).await.unwrap());
    }
    let early = common::within(&mut ada_events, std::time::Duration::from_secs(2), |event| match event {
        ClientEvent::Outgoing { message } if message.delivery == Some(Delivery::Sent) => Some(()),
        _ => None,
    })
    .await;
    assert!(early.is_none(), "nothing goes while the network is down");
    assert_eq!(ada.outbox(&room).await.unwrap().len(), 3, "the texts wait, shown as pending");

    watched.restore();
    let mut received = Vec::new();
    while received.len() < 3 {
        let text = first(&mut bob_events, |event| match event {
            ClientEvent::Message { message } if message.text.starts_with("Offline") => Some(message.text),
            _ => None,
        })
        .await;
        received.push(text);
    }
    assert_eq!(received, ["Offline 1", "Offline 2", "Offline 3"], "they arrive once each, in the order written");
    sent(&mut ada_events, &queued[2].id).await;
    assert!(ada.outbox(&room).await.unwrap().is_empty(), "the outbox empties once the relay took them");
    assert_eq!(watched.conflicts(), 0);
}
