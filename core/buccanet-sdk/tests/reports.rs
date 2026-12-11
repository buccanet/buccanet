//! Reporting a person on a real relay. Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test reports -- --ignored`.

mod common;

use buccanet_sdk::{ClientEvent, DeviceKind, Report, ReportReason, RoomPolicy};

use common::{device, first, running};

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_member_reports_another_with_the_message_it_chose() {
    let ((ada, mut ada_events), (eve, _eve_events)) = (device("Ada", DeviceKind::Human).await, device("Eve", DeviceKind::Human).await);
    let room = ada.create_room(Some("Crew".into()), RoomPolicy::default()).await.unwrap().room_id;
    let pending = eve.join(&ada.create_invite(&room).await.unwrap()).await.unwrap();
    ada.approve(&room, &pending.request_id).await.unwrap();
    let ada_run = running(&ada);
    eve.sync().await.unwrap();
    eve.send_text(&room, "an offending text").await.unwrap();
    let seq = first(&mut ada_events, |event| match event {
        ClientEvent::Message { message } if message.room_id == room && message.system.is_none() => Some(message.seq),
        _ => None,
    })
    .await;

    let report = Report {
        room_id: Some(room.clone()),
        subject: eve.device_id(),
        reason: ReportReason::Harassment,
        details: Some("Eve keeps writing this".into()),
        message_seqs: vec![seq],
    };
    let report_id = ada.report(report.clone()).await.unwrap();
    assert!(!report_id.is_empty());

    let itself = Report { subject: ada.device_id(), ..report.clone() };
    assert!(ada.report(itself).await.is_err(), "nobody reports itself");
    let unknown_message = Report { message_seqs: vec![seq + 100], ..report };
    assert!(ada.report(unknown_message).await.is_err(), "only messages this device holds are quoted");
    ada_run.abort();
}
