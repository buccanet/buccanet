//! One time friend names between devices on a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test handles -- --ignored`.

use std::sync::Arc;
use std::time::Duration;

use buccanet_protocol::api::codes;
use buccanet_sdk::{Client, ClientEvent, ClientHost, DeviceKind};
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

/// Hands every event to the test.
struct Events(UnboundedSender<ClientEvent>);

impl ClientHost for Events {
    fn on_event(&self, event: ClientEvent) {
        let _ = self.0.unbounded_send(event);
    }

    fn save_state(&self, _state: Vec<u8>) {}
}

fn relay() -> String {
    std::env::var("BUCCANET_TEST_RELAY").expect("BUCCANET_TEST_RELAY names a local relay")
}

async fn device(name: &str, kind: DeviceKind) -> (Client, UnboundedReceiver<ClientEvent>) {
    let (sender, events) = unbounded();
    let client = Client::register(&relay(), name, kind, Arc::new(Events(sender))).await.expect("the relay registers a device");
    (client, events)
}

/// Follows a device's stream in the background until the test ends.
fn running(client: &Client) -> tokio::task::JoinHandle<()> {
    let client = client.clone();
    tokio::spawn(async move { client.run().await })
}

/// The first event `pick` takes, within 30 seconds.
async fn first<T>(events: &mut UnboundedReceiver<ClientEvent>, mut pick: impl FnMut(ClientEvent) -> Option<T>) -> T {
    let wait = async {
        loop {
            if let Some(found) = pick(events.next().await.expect("the client keeps running")) {
                return found;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(30), wait).await.expect("the event arrives within 30 seconds")
}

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
