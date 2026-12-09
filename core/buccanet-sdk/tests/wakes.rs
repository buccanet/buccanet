//! A relay wakes the devices of a room through the push gateway, over a real relay. The test plays
//! the gateway: it listens where the relay's `WAKE_GATEWAY_URL` points and opens the handles with
//! the private key whose public half is the relay's `WAKE_PUBLIC_KEY`. Start the relay with
//! `WAKE_GATEWAY_URL=http://127.0.0.1:8769/wake`, any `WAKE_GATEWAY_TOKEN` and that public key, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 BUCCANET_TEST_GATEWAY=127.0.0.1:8769 BUCCANET_TEST_WAKE_PRIVATE=<key>
//! cargo test -p buccanet-sdk --test wakes -- --ignored`.

mod common;

use std::time::Duration;

use buccanet_protocol::b64;
use buccanet_protocol::wake::{self, PushTarget, WakeBatch, WakeKind};
use buccanet_sdk::{ClientEvent, DeviceKind, NotificationLevel, Platform, RoomPolicy};
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use common::{device, first, running};

/// What the relay posted to the gateway: the raw body, and the targets and kinds opened from it.
struct Posted {
    body: String,
    wakes: Vec<(PushTarget, WakeKind)>,
}

/// The gateway's side: every batch the relay posts, answered with no token gone.
async fn gateway() -> UnboundedReceiver<String> {
    let address = std::env::var("BUCCANET_TEST_GATEWAY").expect("BUCCANET_TEST_GATEWAY names where the relay posts wakes");
    let listener = TcpListener::bind(&address).await.expect("the gateway address is free");
    let (sender, receiver) = unbounded();
    tokio::spawn(async move {
        while let Ok((connection, _)) = listener.accept().await {
            tokio::spawn(serve(connection, sender.clone()));
        }
    });
    receiver
}

/// Reads the requests of one connection, hands each body over, and answers `{"gone":[]}`.
async fn serve(mut connection: TcpStream, bodies: UnboundedSender<String>) {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let Some(end) = buffer.windows(4).position(|window| window == b"\r\n\r\n") else {
            match connection.read(&mut chunk).await {
                Ok(read @ 1..) => buffer.extend_from_slice(&chunk[..read]),
                _ => return,
            }
            continue;
        };
        let head = String::from_utf8_lossy(&buffer[..end]).to_lowercase();
        let length = head.lines().find_map(|line| line.strip_prefix("content-length:")).and_then(|value| value.trim().parse().ok());
        let length: usize = length.unwrap_or(0);
        while buffer.len() < end + 4 + length {
            match connection.read(&mut chunk).await {
                Ok(read @ 1..) => buffer.extend_from_slice(&chunk[..read]),
                _ => return,
            }
        }
        let body: Vec<u8> = buffer.drain(..end + 4 + length).skip(end + 4).collect();
        assert!(head.contains("authorization: bearer "), "the relay names itself to the gateway");
        let _ = bodies.unbounded_send(String::from_utf8_lossy(&body).into_owned());
        let answer = b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 11\r\n\r\n{\"gone\":[]}";
        if connection.write_all(answer).await.is_err() {
            return;
        }
    }
}

/// The next batch the relay posts within `wait`, opened with the gateway's key.
async fn next_batch(bodies: &mut UnboundedReceiver<String>, wait: Duration) -> Option<Posted> {
    let body = tokio::time::timeout(wait, bodies.next()).await.ok()??;
    let private = std::env::var("BUCCANET_TEST_WAKE_PRIVATE").expect("BUCCANET_TEST_WAKE_PRIVATE holds the gateway key");
    let private = b64::decode(&private).expect("the gateway key is base64");
    let batch: WakeBatch = serde_json::from_str(&body).expect("the relay posts a batch of wakes");
    let wakes =
        batch.wakes.iter().map(|one| (wake::open(&private, &one.sealed).expect("a handle opens with the gateway key"), one.kind)).collect();
    Some(Posted { body, wakes })
}

fn target(platform: Platform, token: &str) -> PushTarget {
    PushTarget { platform, token: token.into() }
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY, set up to wake through BUCCANET_TEST_GATEWAY"]
async fn a_room_wakes_its_members_through_the_gateway_and_never_names_itself() {
    let mut bodies = gateway().await;
    let (ada, _ada_events) = device("Ada", DeviceKind::Human).await;
    let ((bob, mut bob_events), (carol, mut carol_events)) =
        (device("Bob", DeviceKind::Human).await, device("Carol", DeviceKind::Human).await);
    let (_ada_run, _bob_run, _carol_run) = (running(&ada), running(&bob), running(&carol));
    bob.set_push_token(Platform::Fcm, "bob-token".into()).await.unwrap();
    carol.set_push_token(Platform::Apns, "carol-token".into()).await.unwrap();
    let room = ada.create_room(Some("Crew".into()), RoomPolicy { approval: true, ..RoomPolicy::default() }).await.unwrap().room_id;
    let link = ada.create_invite(&room).await.unwrap();

    // Both ask before either is in, so a request arriving wakes nobody yet.
    let (bob_asked, carol_asked) = (bob.join(&link).await.unwrap(), carol.join(&link).await.unwrap());
    ada.approve(&room, &bob_asked.request_id).await.unwrap();
    ada.approve(&room, &carol_asked.request_id).await.unwrap();
    let mut answers = Vec::new();
    while answers.len() < 2 {
        answers.extend(next_batch(&mut bodies, Duration::from_secs(10)).await.expect("each answer wakes its requester").wakes);
    }
    answers.sort_by(|left, right| left.0.token.cmp(&right.0.token));
    let decided =
        vec![(target(Platform::Fcm, "bob-token"), WakeKind::Decision), (target(Platform::Apns, "carol-token"), WakeKind::Decision)];
    assert_eq!(answers, decided);
    first(&mut bob_events, |event| matches!(event, ClientEvent::JoinedRoom { room: info } if info.room_id == room).then_some(())).await;
    first(&mut carol_events, |event| matches!(event, ClientEvent::JoinedRoom { room: info } if info.room_id == room).then_some(())).await;
    // Each call returns once the handles changed, so the room's handles are settled after both.
    bob.set_room_notifications(&room, NotificationLevel::Every).await.unwrap();
    carol.set_room_notifications(&room, NotificationLevel::Off).await.unwrap();

    ada.send_text(&room, "Ahoy").await.unwrap();
    let woken = next_batch(&mut bodies, Duration::from_secs(10)).await.expect("a message wakes the room");
    assert_eq!(woken.wakes, vec![(target(Platform::Fcm, "bob-token"), WakeKind::Message)], "Carol set the room to off");
    assert!(!woken.body.contains(&room), "the gateway never learns the room");
    assert!(!woken.body.contains("bob-token"), "the relay hands the token over sealed");

    ada.send_text(&room, "Again").await.unwrap();
    assert!(next_batch(&mut bodies, Duration::from_secs(3)).await.is_none(), "a handle waits its interval between two wakes");
}
