//! An admin turns approval of new members off and on after the room exists, over a real relay
//! that knows `setPolicy`. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test approval -- --ignored`.

mod common;

use buccanet_sdk::{ClientEvent, DeviceKind, RoomPolicy, SettingsEdit, SystemEvent};

use common::{device, first, running};

fn approval(on: bool) -> SettingsEdit {
    SettingsEdit { approval: Some(on), ..SettingsEdit::default() }
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn turning_approval_off_lets_in_who_waits_and_turning_it_on_makes_the_next_wait() {
    let ((ada, mut ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let (_ada_run, _bob_run) = (running(&ada), running(&bob));
    let room = ada.create_room(Some("Crew".into()), RoomPolicy { approval: true, ..RoomPolicy::default() }).await.unwrap().room_id;
    let link = ada.create_invite(&room).await.unwrap();
    assert!(bob.preview_invite(&link).await.unwrap().approval);

    let asked = bob.join(&link).await.unwrap();
    first(&mut ada_events, |event| {
        matches!(event, ClientEvent::JoinRequested { request } if request.request_id == asked.request_id).then_some(())
    })
    .await;
    let changed = ada.set_room_settings(&room, approval(false)).await.unwrap();
    assert!(!changed.policy.approval);
    first(&mut bob_events, |event| matches!(event, ClientEvent::JoinedRoom { room: info } if info.room_id == room).then_some(())).await;
    assert!(!bob.preview_invite(&link).await.unwrap().approval, "the relay's preview follows the group");
    let line = first(&mut ada_events, |event| match event {
        ClientEvent::Message { message } if message.room_id == room => {
            message.system.filter(|system| matches!(system, SystemEvent::Approval { .. }))
        }
        _ => None,
    })
    .await;
    assert_eq!(line, SystemEvent::Approval { on: false }, "members see that new members join without approval");

    let too_few = SettingsEdit { max_members: Some(1), ..SettingsEdit::default() };
    assert!(ada.set_room_settings(&room, too_few).await.is_err(), "fewer seats than members is refused");
    let wider = ada.set_room_settings(&room, SettingsEdit { max_members: Some(64), ..approval(true) }).await.unwrap();
    assert!(wider.policy.approval && wider.policy.max_members == 64);
    let (cat, _cat_events) = device("Cat", DeviceKind::Human).await;
    let _cat_run = running(&cat);
    let waiting = cat.join(&link).await.unwrap();
    first(&mut ada_events, |event| {
        matches!(event, ClientEvent::JoinRequested { request } if request.request_id == waiting.request_id).then_some(())
    })
    .await;
    let pending = ada.pending_requests(&room).await.unwrap();
    assert!(pending.iter().any(|request| request.request_id == waiting.request_id), "with approval on again, Cat waits for an admin");
}
