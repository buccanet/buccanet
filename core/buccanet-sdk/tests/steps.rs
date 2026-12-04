//! The step an agent at work names, seen by the members of its room over a real relay. Start a local
//! relay, then run `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test steps -- --ignored`.

mod common;

use buccanet_sdk::{ClientEvent, DeviceKind, Presence, RoomPolicy};

use common::{device, first, running};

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
