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
