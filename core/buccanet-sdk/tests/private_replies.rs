//! Answering a message of an announcement room in a direct chat with its author, on a real relay.
//! Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-sdk --test private_replies -- --ignored`.

mod common;

use buccanet_sdk::{ChatMessage, Client, ClientEvent, DeviceKind, Quote, RoomPolicy, SettingsEdit};
use futures::channel::mpsc::UnboundedReceiver;

use common::{device, first, running};

/// The quote of a private reply, which names the room the answered message was posted in.
fn origin_of(quote: &Quote) -> (&str, Option<&str>) {
    let origin = quote.origin.as_ref().expect("a private reply names its room");
    (origin.room_id.as_str(), origin.room_title.as_deref())
}

fn reply_quote(message: &ChatMessage) -> &Quote {
    message.reply_to.as_ref().expect("the reply quotes the announcement")
}

/// Ada's announcement room with Bob in it, both following their streams, and Ada's announcement
/// as Bob received it.
struct Announced {
    ada: Client,
    ada_events: UnboundedReceiver<ClientEvent>,
    bob: Client,
    news: String,
    announcement: String,
    _runs: [tokio::task::JoinHandle<()>; 2],
}

async fn announce() -> Announced {
    let ((ada, ada_events), (bob, mut bob_events)) = (device("Ada", DeviceKind::Human).await, device("Bob", DeviceKind::Human).await);
    let news = ada.create_room(Some("News".into()), RoomPolicy::default()).await.unwrap().room_id;
    ada.set_room_settings(&news, SettingsEdit { admins_only: Some(true), ..SettingsEdit::default() }).await.unwrap();
    let pending = bob.join(&ada.create_invite(&news).await.unwrap()).await.unwrap();
    ada.approve(&news, &pending.request_id).await.unwrap();
    let runs = [running(&ada), running(&bob)];
    // Ada's card reaches Bob with her mailbox once her device has opened one.
    first(&mut bob_events, |event| match event {
        ClientEvent::RoomUpdated { room } if room.room_id == news => {
            room.members.iter().any(|member| member.name == "Ada" && member.invitable && member.person_id.is_some()).then_some(())
        }
        _ => None,
    })
    .await;
    let announcement = ada.queue_text(&news, "Release on Friday").await.unwrap().id;
    first(&mut bob_events, |event| match event {
        ClientEvent::Message { message } if message.id == announcement => Some(()),
        _ => None,
    })
    .await;
    Announced { ada, ada_events, bob, news, announcement, _runs: runs }
}

/// Ada accepts the chat of Bob, who is no contact of hers, and reads what his device shares.
async fn accept_direct(room: &mut Announced, direct: &str) -> Vec<ChatMessage> {
    let letter = first(&mut room.ada_events, |event| match event {
        ClientEvent::Invited { invitation } => Some(invitation.letter_id),
        _ => None,
    })
    .await;
    room.ada.accept_invitation(&letter).await.unwrap();
    first(&mut room.ada_events, |event| match event {
        ClientEvent::HistoryImported { room_id, .. } if room_id == direct => Some(()),
        _ => None,
    })
    .await;
    room.ada.messages(direct, 0).await.unwrap()
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_member_answers_an_announcement_in_a_direct_chat_with_its_author() {
    let mut room = announce().await;
    let (news, announcement) = (room.news.clone(), room.announcement.clone());
    assert!(room.bob.queue_text(&news, "Great").await.is_err(), "only admins write in an announcement room");
    let actions = room.bob.message_actions(&news, &announcement).await.unwrap();
    assert!(actions.reply_privately && !actions.reply, "a member who cannot write answers privately, never in the room");
    assert!(!room.ada.message_actions(&news, &announcement).await.unwrap().reply_privately, "nobody answers their own message privately");

    let sent = room.bob.reply_privately(&news, &announcement, "Can I help with the release?").await.unwrap();
    let direct = sent.room.room_id.clone();
    assert!(sent.room.peer.is_some() && direct != news, "the answer goes to a direct chat");
    assert_eq!(origin_of(reply_quote(&sent.message)), (news.as_str(), Some("News")));
    assert!(room.bob.messages(&news, 0).await.unwrap().iter().all(|message| message.id != sent.message.id), "nothing reaches the room");

    let held = accept_direct(&mut room, &direct).await;
    let answer = held.iter().find(|message| message.text == "Can I help with the release?").expect("Ada holds the answer");
    let quote = reply_quote(answer);
    assert_eq!(origin_of(quote), (news.as_str(), Some("News")), "Replying to You · News");
    assert!(quote.available && quote.own && quote.id == announcement, "a tap opens News at the announcement");
    assert_eq!(quote.excerpt, "Release on Friday");
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn a_private_reply_written_in_the_composer_keeps_its_quote_until_sent() {
    let mut room = announce().await;
    let (news, announcement) = (room.news.clone(), room.announcement.clone());
    let opened = room.bob.open_private_reply(&news, &announcement).await.unwrap();
    let draft = opened.draft_reply.clone().expect("the draft quotes the announcement");
    assert_eq!(origin_of(&draft), (news.as_str(), Some("News")));
    room.bob.set_draft(&opened.room_id, "Also", Some(&announcement)).await.unwrap();
    assert!(room.bob.room(&opened.room_id).await.unwrap().draft_reply.is_some(), "typing keeps the quote");
    // An app may empty the draft as it sends: the answer still finds its quote.
    room.bob.set_draft(&opened.room_id, "", None).await.unwrap();
    let sent = room.bob.queue_reply(&opened.room_id, "Also, the notes are ready", &announcement).await.unwrap();
    assert_eq!(origin_of(sent.reply_to.as_ref().expect("the answer quotes the announcement")).0, news);
    assert!(room.bob.room(&opened.room_id).await.unwrap().draft_reply.is_none(), "sending clears the draft");

    let held = accept_direct(&mut room, &opened.room_id).await;
    let answer = held.iter().find(|message| message.text == sent.text).expect("Ada holds the answer");
    assert!(reply_quote(answer).available && origin_of(reply_quote(answer)).0 == news);
}
