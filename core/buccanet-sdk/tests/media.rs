//! Photos and files on a real relay: the description first, the bytes in chunks after it, joined
//! and checked on the receiving device, and gone from every device once deleted for everyone.
//! Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test media -- --ignored`.

mod common;

use std::sync::Arc;

use buccanet_sdk::media_store::FileStore;
use buccanet_sdk::{AttachmentDraft, AttachmentKind, ChatMessage, Client, ClientEvent, DeviceKind, RoomPolicy, TransferState};
use futures::channel::mpsc::UnboundedReceiver;

use common::{device, first, running};

/// A media store of its own for each device of the test.
fn store(name: &str) -> Arc<FileStore> {
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("media-{name}-{}", uuid::Uuid::new_v4()));
    Arc::new(FileStore::new(root))
}

/// A thumbnail: the PNG signature is what receivers check.
fn thumbnail() -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend([7; 200]);
    png
}

async fn message_where(events: &mut UnboundedReceiver<ClientEvent>, check: impl Fn(&ChatMessage) -> bool) -> ChatMessage {
    first(events, |event| match event {
        ClientEvent::Message { message } | ClientEvent::MessageUpdated { message } if check(&message) => Some(message),
        _ => None,
    })
    .await
}

async fn crew() -> (Client, UnboundedReceiver<ClientEvent>, Client, UnboundedReceiver<ClientEvent>, String) {
    let ((ada, ada_events), (bob, bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    ada.set_media_store(store("ada"));
    bob.set_media_store(store("bob"));
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = bob.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    bob.sync().await.unwrap();
    running(&ada);
    running(&bob);
    (ada, ada_events, bob, bob_events, room)
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_photo_reaches_the_room_in_chunks_and_leaves_every_device_when_deleted() {
    let (ada, mut ada_events, bob, mut bob_events, room) = crew().await;
    let bytes: Vec<u8> = (0..200_000u32).map(|n| (n % 251) as u8).collect();
    let draft = AttachmentDraft {
        kind: Some(AttachmentKind::Image),
        mime: "image/jpeg".into(),
        bytes: bytes.clone(),
        width: Some(1200),
        height: Some(900),
        thumbnail: thumbnail(),
        ..AttachmentDraft::default()
    };
    let queued = ada.queue_media(&room, "", vec![draft], None).await.unwrap();
    let attachment = queued.attachments[0].clone();
    assert_eq!((attachment.state, attachment.total, queued.text.as_str()), (TransferState::Uploading, 4, ""), "a photo needs no caption");

    let arrived = message_where(&mut bob_events, |message| message.id == queued.id).await;
    assert_eq!((arrived.attachments[0].width, arrived.attachments[0].state), (Some(1200), TransferState::Downloading));
    let ready =
        |message: &ChatMessage| message.id == queued.id && message.attachments.first().is_some_and(|a| a.state == TransferState::Ready);
    message_where(&mut bob_events, ready).await;
    assert_eq!(bob.media(&attachment.id).await, Some(bytes), "the bytes arrive whole");
    assert_eq!(bob.media_thumbnail(&attachment.id).await, Some(thumbnail()));
    message_where(&mut ada_events, ready).await;

    ada.delete_for_everyone(&room, &queued.id).await.unwrap();
    message_where(&mut bob_events, |message| message.id == queued.id && message.deleted).await;
    for _ in 0..50 {
        if bob.media(&attachment.id).await.is_none() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(bob.media(&attachment.id).await, None, "a deleted photo leaves the device");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_long_history_pages_back_to_its_first_message_from_the_store() {
    let (ada, _ada_events) = device("Ada", DeviceKind::Human).await;
    ada.set_media_store(store("reader"));
    let room = ada.create_room(Some("Long".into()), RoomPolicy::default()).await.unwrap().room_id;
    let mut writers = Vec::new();
    for name in ["Bob", "Cy", "Dee", "Eve", "Fay"] {
        let (writer, _events) = device(name, DeviceKind::Human).await;
        let pending = writer.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
        ada.approve(&room, &pending.request_id).await.unwrap();
        writer.sync().await.unwrap();
        writers.push(writer);
    }
    let sends = writers.iter().enumerate().map(|(lane, writer)| {
        let room = room.clone();
        async move {
            // 90 each stays under a device's pace of 120 posts a minute in a room.
            for n in 0..90 {
                writer.send_text(&room, &format!("note {}", lane * 90 + n)).await.unwrap();
            }
        }
    });
    futures::future::join_all(sends).await;
    ada.sync().await.unwrap();

    let mut texts = Vec::new();
    let mut before = None;
    loop {
        let page = ada.messages_page(&room, before, 120).await.unwrap();
        before = page.messages.first().map(|message| message.seq);
        let mut older: Vec<String> = page.messages.iter().filter(|m| m.system.is_none()).map(|m| m.text.clone()).collect();
        older.append(&mut texts);
        texts = older;
        if !page.more_before {
            break;
        }
    }
    assert_eq!(texts.len(), 450, "every message is there, the oldest from the store");
    let found = ada.search_room(&room, "note 3").await.unwrap();
    assert!(found.iter().any(|hit| hit.message.text == "note 3"), "search reaches the oldest page");
    let oldest = &found.iter().find(|hit| hit.message.text == "note 3").unwrap().message;
    let around = ada.message_window(&room, &oldest.id, 2).await.unwrap().unwrap();
    assert!(around.messages.iter().any(|message| message.id == oldest.id), "a jump reaches an old message");
    let answer = ada.queue_reply(&room, "Back to this one", &oldest.id).await.unwrap();
    let quote = answer.reply_to.unwrap();
    assert!(quote.available && quote.excerpt == "note 3", "a reply quotes an old message from its page");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_stopped_upload_resumes_where_it_stopped() {
    let ((ada, mut ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    ada.set_media_store(store("ada"));
    bob.set_media_store(store("bob"));
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = bob.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    bob.sync().await.unwrap();
    running(&bob);

    let bytes: Vec<u8> = (0..300_000u32).map(|n| (n % 241) as u8).collect();
    let draft = AttachmentDraft {
        kind: Some(AttachmentKind::File),
        mime: "application/pdf".into(),
        bytes: bytes.clone(),
        ..AttachmentDraft::default()
    };
    let queued = ada.queue_media(&room, "The report", vec![draft], None).await.unwrap();
    let attachment = queued.attachments[0].id.clone();
    ada.cancel_upload(&room, &attachment).await.unwrap();
    // The bubble still waiting in the outbox shows the stopped upload at once.
    first(&mut ada_events, |event| match event {
        ClientEvent::Outgoing { message } if message.id == queued.id => {
            message.attachments.first().is_some_and(|a| a.state == TransferState::Failed).then_some(())
        }
        _ => None,
    })
    .await;
    ada.flush_outbox().await;
    let arrived = message_where(&mut bob_events, |message| message.id == queued.id).await;
    assert_eq!(arrived.attachments[0].state, TransferState::Downloading, "the description arrives while the bytes wait");

    ada.resume_upload(&room, &attachment).await.unwrap();
    ada.flush_outbox().await;
    let ready =
        |message: &ChatMessage| message.id == queued.id && message.attachments.first().is_some_and(|a| a.state == TransferState::Ready);
    message_where(&mut bob_events, ready).await;
    assert_eq!(bob.media(&attachment).await, Some(bytes));
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_three_megabyte_photo_goes_out_within_half_a_minute_on_the_media_pace() {
    let (ada, mut ada_events, _bob, mut bob_events, room) = crew().await;
    let bytes: Vec<u8> = (0..3_000_000u32).map(|n| (n % 239) as u8).collect();
    let draft = AttachmentDraft { kind: Some(AttachmentKind::Image), mime: "image/jpeg".into(), bytes, ..AttachmentDraft::default() };
    let started = std::time::Instant::now();
    let queued = ada.queue_media(&room, "", vec![draft], None).await.unwrap();
    let ready =
        |message: &ChatMessage| message.id == queued.id && message.attachments.first().is_some_and(|a| a.state == TransferState::Ready);
    message_where(&mut ada_events, ready).await;
    let sent = started.elapsed();
    message_where(&mut bob_events, ready).await;
    assert!(sent.as_secs() < 30, "48 chunks went out in {sent:?}");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_forwarded_photo_brings_its_bytes_and_caption() {
    let (ada, mut ada_events, bob, mut bob_events, room) = crew().await;
    let bytes: Vec<u8> = (0..60_000u32).map(|n| (n % 233) as u8).collect();
    let draft = AttachmentDraft {
        kind: Some(AttachmentKind::Image),
        mime: "image/jpeg".into(),
        bytes: bytes.clone(),
        ..AttachmentDraft::default()
    };
    let sent = ada.queue_media(&room, "The harbour", vec![draft], None).await.unwrap();
    let ready = |id: String| {
        move |message: &ChatMessage| message.id == id && message.attachments.first().is_some_and(|a| a.state == TransferState::Ready)
    };
    message_where(&mut bob_events, ready(sent.id.clone())).await;

    let pair = bob.create_room(Some("Pair".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = ada.join(&bob.create_invite(&pair).await.unwrap()).await.unwrap();
    bob.approve(&pair, &pending.request_id).await.unwrap();
    first(&mut ada_events, |event| matches!(event, ClientEvent::JoinedRoom { room } if room.room_id == pair).then_some(())).await;

    let huge = AttachmentDraft {
        kind: Some(AttachmentKind::File),
        mime: "application/zip".into(),
        bytes: vec![0; 16 * 1024 * 1024 + 1],
        ..AttachmentDraft::default()
    };
    let refused = bob.queue_media(&room, "", vec![huge], None).await.unwrap_err();
    assert_eq!(refused.code(), Some(buccanet_sdk::ATTACHMENT_TOO_LARGE_CODE), "a file too large says so by its code");
    let actions = bob.message_actions(&room, &sent.id).await.unwrap();
    assert!(actions.forward && !actions.forward_needs_download, "a photo held on the device can be forwarded");
    let forwarded = bob.forward_message(&room, &sent.id, std::slice::from_ref(&pair)).await.unwrap().remove(0);
    let arrived = message_where(&mut ada_events, ready(forwarded.id.clone())).await;
    assert!(arrived.forwarded && arrived.text == "The harbour", "the caption goes with it, marked forwarded");
    assert_eq!(ada.media(&arrived.attachments[0].id).await, Some(bytes), "and so does the photo");
    let found = bob.search_kind("harbour", buccanet_sdk::SharedKind::Media).await;
    assert_eq!(found.len(), 2, "search by kind finds the photo and its forwarded copy: {found:?}");
    let found = ada.search_kind("harbour", buccanet_sdk::SharedKind::Media).await;
    assert_eq!(found.len(), 2, "on the receiving side too: {found:?}");
}
