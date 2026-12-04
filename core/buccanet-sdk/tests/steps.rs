//! The step an agent at work names, seen by the members of its room over a real relay. Start a local
//! relay, then run `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test steps -- --ignored`.

use std::sync::Arc;
use std::time::Duration;

use buccanet_sdk::{Client, ClientEvent, ClientHost, DeviceKind, Presence, RoomPolicy};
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
async fn members_see_the_step_of_an_agent_at_work_until_it_answers() {
    let ((ada, mut ada_events), (bot, _bot_events)) = (device("Ada", DeviceKind::Human).await, device("Bot", DeviceKind::Agent).await);
    let room = ada.create_room(Some("Steps".into()), RoomPolicy { approval: true, ..RoomPolicy::default() }).await.unwrap().room_id;
    let pending = bot.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    bot.sync().await.unwrap();
    bot.sync().await.unwrap();
    ada.sync().await.unwrap();

    let (ada_run, bot_run) = (running(&ada), running(&bot));
    first(&mut ada_events, |event| matches!(event, ClientEvent::Connection { live: true }).then_some(())).await;
    let bot_id = bot.device_id();
    let step_of_bot = |presence: Presence| {
        let bot_id = bot_id.clone();
        move |event: ClientEvent| match event {
            ClientEvent::Activity { activity, .. } if activity.device_id == bot_id && activity.presence == presence => Some(activity.step),
            _ => None,
        }
    };
    assert!(bot.set_step(&room, &"x".repeat(81)).await.is_err(), "a step holds 80 characters at most");
    bot.set_step(&room, "  Drafting\n release notes ").await.unwrap();
    let step = first(&mut ada_events, |event| step_of_bot(Presence::Working)(event).flatten()).await;
    assert_eq!(step, "Drafting release notes");
    bot.set_step(&room, "Testing the build").await.unwrap();
    let step = first(&mut ada_events, |event| step_of_bot(Presence::Working)(event).flatten()).await;
    assert_eq!(step, "Testing the build");
    bot.set_working(&room, false).await.unwrap();
    let after = first(&mut ada_events, step_of_bot(Presence::Online)).await;
    assert_eq!(after, None, "the step clears once the agent is done");
    ada_run.abort();
    bot_run.abort();
}
