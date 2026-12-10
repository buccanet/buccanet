//! The agent burst over a real relay: rooms have no limit by default, and an admin's client lifts
//! the former default of 40 in a room that still holds it. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test bursts -- --ignored`.

mod common;

use buccanet_sdk::{Client, ClientEvent, DeviceKind, NO_AGENT_BURST, RoomPolicy};
use futures::channel::mpsc::UnboundedReceiver;

use common::{device, first, running};

/// The agent texts sent in a row: one past the former default.
const PAST_FORMER_DEFAULT: usize = 41;

/// Ada creates a room with `policy` and lets the agent Bot in. Returns Bot's events too.
async fn room_with_agent(policy: RoomPolicy) -> (Client, (Client, UnboundedReceiver<ClientEvent>), String) {
    let ((ada, _ada_events), (bot, bot_events)) = (device("Ada", DeviceKind::Human).await, device("Bot", DeviceKind::Agent).await);
    let room = ada.create_room(Some("Bursts".into()), policy).await.unwrap().room_id;
    let pending = bot.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    bot.sync().await.unwrap();
    bot.sync().await.unwrap();
    (ada, (bot, bot_events), room)
}

async fn send_in_a_row(bot: &Client, room: &str) {
    for count in 1..=PAST_FORMER_DEFAULT {
        bot.send_text(room, &format!("backup {count}")).await.unwrap_or_else(|error| panic!("text {count} refused: {error}"));
    }
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_new_room_has_no_agent_burst() {
    let (_ada, (bot, _bot_events), room) = room_with_agent(RoomPolicy::default()).await;
    assert_eq!(bot.room(&room).await.unwrap().policy.agent_burst, NO_AGENT_BURST);
    send_in_a_row(&bot, &room).await;
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn an_admin_lifts_the_former_default_burst_when_it_starts() {
    let (ada, (bot, mut bot_events), room) = room_with_agent(RoomPolicy { agent_burst: 40, ..RoomPolicy::default() }).await;
    assert_eq!(bot.room(&room).await.unwrap().policy.agent_burst, 40);

    let (bot_run, ada_run) = (running(&bot), running(&ada));
    let lifted = |event: ClientEvent| match event {
        ClientEvent::RoomUpdated { room: info } if info.policy.agent_burst == NO_AGENT_BURST => Some(()),
        _ => None,
    };
    first(&mut bot_events, lifted).await;
    send_in_a_row(&bot, &room).await;
    ada_run.abort();
    bot_run.abort();
}
