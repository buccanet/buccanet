//! What an admin's own commits tell its host, with no stream running, over a real relay. Start a local
//! relay, then run `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test admins -- --ignored`.

mod common;

use buccanet_sdk::{ClientEvent, DeviceKind, RoomPolicy};

use common::{device, first};

/// The members of `room` as the next update of that room lists them.
fn members_of(room: &str) -> impl FnMut(ClientEvent) -> Option<Vec<String>> + '_ {
    move |event| match event {
        ClientEvent::RoomUpdated { room: info } if info.room_id == room => {
            Some(info.members.into_iter().map(|member| member.device_id).collect())
        }
        _ => None,
    }
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn the_room_updates_once_an_admin_lets_a_member_in_or_removes_it() {
    let ((ada, mut ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let room = ada.create_room(Some("Crew".into()), RoomPolicy { approval: true, ..RoomPolicy::default() }).await.unwrap().room_id;
    let pending = bob.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    let bob_id = bob.device_id();

    ada.approve(&room, &pending.request_id).await.unwrap();
    let mut updates = members_of(&room);
    let members = first(&mut ada_events, |event| updates(event).filter(|members| members.contains(&bob_id))).await;
    assert_eq!(members.len(), 2, "the update lists Ada and Bob");

    bob.sync().await.unwrap();
    bob.queue_text(&room, "Written offline").await.unwrap();
    bob.set_draft(&room, "Half a thought", None).await.unwrap();
    ada.remove_member(&room, &bob_id).await.unwrap();
    let members = first(&mut ada_events, |event| updates(event).filter(|members| !members.contains(&bob_id))).await;
    assert_eq!(members, vec![ada.device_id()], "the update after the removal lists Ada alone");

    // What Bob wrote and never sent comes back with the news that he is out.
    let unsent = first(&mut bob_events, |event| match event {
        ClientEvent::LeftRoom { room_id, unsent, .. } if *room_id == room => Some(unsent.clone()),
        _ => None,
    });
    let (unsent, ()) = tokio::join!(unsent, async { bob.sync().await.unwrap() });
    assert_eq!(unsent, vec!["Written offline".to_string(), "Half a thought".to_string()]);
}
