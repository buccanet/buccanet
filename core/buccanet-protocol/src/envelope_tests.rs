//! Round trips and bounds of every envelope.

use super::*;
use crate::photo::{PHOTO_MAX_BYTES, PHOTO_PAD_BUCKET, PHOTO_PAD_RESERVE};

fn text(text: &str, mentions: Vec<String>) -> TextMessage {
    let author = Author { name: "Ada".into(), kind: DeviceKind::Agent };
    let id = Some("Qk3x_9-aZ0bC1dE2fG3hI4".into());
    let at = "2026-11-23T00:00:00Z".into();
    TextMessage {
        id,
        author,
        text: text.into(),
        at,
        mentions,
        reply_to: None,
        forwarded: false,
        attachments: Vec::new(),
        mentions_all: false,
        poll: None,
        event: None,
        link_preview: None,
        contact: None,
    }
}

#[test]
fn text_round_trips_and_unknown_types_are_tolerated() {
    let text = Envelope::Text(Box::new(text("hi @Bob", vec!["bob".into()])));
    assert_eq!(Envelope::decode(&text.encode().unwrap()).unwrap(), text);
    let older = br#"{"v":1,"type":"text","body":{"author":{"name":"A","kind":"human"},"text":"hi","at":"x"}}"#;
    assert!(matches!(Envelope::decode(older).unwrap(), Envelope::Text(message) if message.mentions.is_empty() && message.id.is_none()));
    let bad_id = br#"{"v":1,"type":"text","body":{"id":"x y","author":{"name":"A","kind":"human"},"text":"hi","at":"x"}}"#;
    assert!(matches!(Envelope::decode(bad_id), Err(EnvelopeError::Invalid("message id"))));
    let future = br#"{"v":1,"type":"sticker","body":{"pack":"x"}}"#;
    assert_eq!(Envelope::decode(future).unwrap(), Envelope::Unknown { kind: "sticker".into(), fallback: None });
    assert!(Envelope::decode(br#"{"v":2,"type":"text","body":{}}"#).is_err());
}

#[test]
fn changes_to_a_message_round_trip_and_bound_their_fields() {
    let target = "Qk3x_9-aZ0bC1dE2fG3hI4".to_string();
    let edit = Envelope::Edit(Edit { target: target.clone(), text: "fixed".into(), at: "x".into(), mentions: vec![], question: None });
    let deletion = Envelope::Deletion(Deletion { target: target.clone(), at: "x".into() });
    let reaction = Envelope::Reaction(Reaction { target: target.clone(), emoji: "👍".into() });
    let pin = Envelope::Pin(Pin { target: target.clone(), until_ms: 9 });
    for envelope in [edit, deletion, reaction, pin] {
        assert_eq!(Envelope::decode(&envelope.encode().unwrap()).unwrap(), envelope);
    }
    assert!(Envelope::Reaction(Reaction { target: target.clone(), emoji: "lol".into() }).encode().is_err());
    assert!(Envelope::Edit(Edit { target, text: " ".into(), at: "x".into(), mentions: vec![], question: None }).encode().is_err());
    let reply = crate::mutation::ReplyTo { id: "seq-3".into(), author_name: "Bob".into(), excerpt: "Earlier".into(), origin: None };
    let answer = Envelope::Text(Box::new(TextMessage { reply_to: Some(reply), forwarded: true, ..text("Yes", vec![]) }));
    assert_eq!(Envelope::decode(&answer.encode().unwrap()).unwrap(), answer);
}

#[test]
fn a_private_reply_names_the_room_of_the_message_it_answers() {
    let origin = crate::mutation::ReplyOrigin { room_id: "room-1".into(), room_title: Some("News".into()) };
    let reply = crate::mutation::ReplyTo { id: "seq-3".into(), author_name: "Ada".into(), excerpt: "Release".into(), origin: Some(origin) };
    let answer = Envelope::Text(Box::new(TextMessage { reply_to: Some(reply.clone()), ..text("Thanks", vec![]) }));
    let encoded = answer.encode().unwrap();
    assert_eq!(Envelope::decode(&encoded).unwrap(), answer);
    // A client from before private replies reads the same text with a plain quote.
    let older: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(older["body"]["replyTo"]["origin"]["roomTitle"], "News");
    let plain = r#"{"v":1,"type":"text","body":{"author":{"name":"Bob","kind":"human"},"text":"Thanks","at":"x","replyTo":{"id":"seq-3","authorName":"Ada","excerpt":"Release"}}}"#;
    let Envelope::Text(read) = Envelope::decode(plain.as_bytes()).unwrap() else { panic!("a text") };
    assert_eq!(read.reply_to.and_then(|reply| reply.origin), None);
    let long = crate::mutation::ReplyOrigin { room_id: "r".repeat(crate::mutation::ORIGIN_ROOM_ID_MAX_CHARS + 1), room_title: None };
    let bad = crate::mutation::ReplyTo { origin: Some(long), ..reply };
    assert!(Envelope::Text(Box::new(TextMessage { reply_to: Some(bad), ..text("Thanks", vec![]) })).encode().is_err());
}

#[test]
fn an_unknown_type_brings_its_fallback_text() {
    let later = br#"{"v":1,"type":"sticker","body":{"pack":"x","fallbackText":"[sticker]"}}"#;
    assert_eq!(Envelope::decode(later).unwrap(), Envelope::Unknown { kind: "sticker".into(), fallback: Some("[sticker]".into()) });
    let meta = Envelope::RoomMeta { title: "Crew".into(), description: Some("Weekly sync".into()) };
    assert_eq!(Envelope::decode(&meta.encode().unwrap()).unwrap(), meta);
}

#[test]
fn an_unknown_type_encodes_for_tests_but_never_as_a_known_one() {
    let sticker = Envelope::Unknown { kind: "sticker".into(), fallback: Some("[sticker]".into()) };
    assert_eq!(Envelope::decode(&sticker.encode().unwrap()).unwrap(), sticker);
    let posing = Envelope::Unknown { kind: "text".into(), fallback: Some("not a text".into()) };
    assert!(matches!(posing.encode(), Err(EnvelopeError::UnknownType)), "a known type is refused");
}

#[test]
fn rules_round_trip_alone_and_inside_a_history_share() {
    let rules = RoomRules { version: 2, text: "Only the OCR project.".into() };
    let alone = Envelope::RoomRules(rules.clone());
    assert_eq!(Envelope::decode(&alone.encode().unwrap()).unwrap(), alone);
    let author = Author { name: "Ada".into(), kind: DeviceKind::Human };
    let share = Envelope::HistoryShare {
        shared_by: author,
        title: None,
        rules: Some(rules),
        messages: vec![],
        description: None,
        photo: Vec::new(),
    };
    assert_eq!(Envelope::decode(&share.encode().unwrap()).unwrap(), share);
    let older = br#"{"v":1,"type":"history_share","body":{"sharedBy":{"name":"A","kind":"human"},"title":null,"messages":[]}}"#;
    assert!(matches!(Envelope::decode(older).unwrap(), Envelope::HistoryShare { rules: None, .. }));
}

#[test]
fn profiles_round_trip_and_bound_their_names() {
    let profile = Profile { device_id: "d".into(), name: "Ada".into(), kind: DeviceKind::Agent, version: 1, signature: vec![1; 64] };
    let profiles = Envelope::Profiles(vec![profile.clone()]);
    assert_eq!(Envelope::decode(&profiles.encode().unwrap()).unwrap(), profiles);
    let unnamed = Envelope::Profiles(vec![Profile { name: " ".into(), ..profile }]);
    assert!(unnamed.encode().is_err());
    let keys = Envelope::AdminKeys(AdminKey { key: vec![1; 32], request_key: vec![2; 32] });
    assert_eq!(Envelope::decode(&keys.encode().unwrap()).unwrap(), keys);
    let sealed = crate::crypto::Sealed { kem_output: vec![5; 32], ciphertext: vec![6; 64] };
    let handover = Envelope::AdminHandover(AdminHandover { device_id: "bob".into(), sealed });
    assert_eq!(Envelope::decode(&handover.encode().unwrap()).unwrap(), handover);
    assert_eq!(Envelope::decode(&Envelope::Leaving.encode().unwrap()).unwrap(), Envelope::Leaving);
}

#[test]
fn photos_round_trip_padded_and_bound_their_image() {
    let image = crate::photo::tests::png(PHOTO_MAX_BYTES);
    let photo = Envelope::Photo(Photo { device_id: "d".into(), version: 3, bytes: image, signature: vec![1; 64], limited: false });
    let encoded = photo.encode().unwrap();
    assert_eq!((encoded.len() + PHOTO_PAD_RESERVE) % PHOTO_PAD_BUCKET, 0);
    assert_eq!(Envelope::decode(&encoded).unwrap(), photo);
    let removed = Envelope::Photo(Photo { device_id: "d".into(), version: 4, bytes: vec![], signature: vec![1; 64], limited: false });
    assert_eq!(Envelope::decode(&removed.encode().unwrap()).unwrap(), removed);
    let oversized = Envelope::Photo(Photo { bytes: crate::photo::tests::png(PHOTO_MAX_BYTES + 1), ..photo_of(&removed) });
    assert!(matches!(oversized.encode(), Err(EnvelopeError::TooLong("photo"))));
    let gif = br#"{"v":1,"type":"photo","body":{"deviceId":"d","version":1,"bytes":"R0lGODlh","signature":"AQ"}}"#;
    assert!(matches!(Envelope::decode(gif), Err(EnvelopeError::Invalid("photo"))));
}

#[test]
fn a_client_that_does_not_know_photos_skips_them() {
    let photo =
        Photo { device_id: "d".into(), version: 1, bytes: crate::photo::tests::png(40_000), signature: vec![1; 64], limited: false };
    let encoded = String::from_utf8(Envelope::Photo(photo).encode().unwrap()).unwrap();
    // An older client reads the padded envelope as a type it does not know.
    let older = encoded.replacen(r#""type":"photo""#, r#""type":"portrait""#, 1);
    assert_eq!(Envelope::decode(older.as_bytes()).unwrap(), Envelope::Unknown { kind: "portrait".into(), fallback: None });
}

#[test]
fn a_limited_photo_says_so_and_an_older_photo_reads_as_open() {
    let photo = Photo { device_id: "d".into(), version: 1, bytes: crate::photo::tests::png(100), signature: vec![1; 64], limited: true };
    let encoded = Envelope::Photo(photo.clone()).encode().unwrap();
    assert_eq!(photo_of(&Envelope::decode(&encoded).unwrap()), photo);
    let open = Photo { limited: false, ..photo };
    let encoded = String::from_utf8(Envelope::Photo(open.clone()).encode().unwrap()).unwrap();
    assert!(!encoded.contains("limited"), "an open photo encodes as older clients wrote it");
    assert_eq!(photo_of(&Envelope::decode(encoded.as_bytes()).unwrap()), open);
}

fn photo_of(envelope: &Envelope) -> Photo {
    match envelope {
        Envelope::Photo(photo) => photo.clone(),
        other => panic!("expected a photo, got {other:?}"),
    }
}

#[test]
fn oversized_fields_are_refused() {
    let long = Envelope::Text(Box::new(text(&"x".repeat(TEXT_MAX_CHARS + 1), vec![])));
    assert!(long.encode().is_err());
    let raw = format!(r#"{{"v":1,"type":"room_meta","body":{{"title":"{}"}}}}"#, "t".repeat(TITLE_MAX_CHARS + 1));
    assert!(Envelope::decode(raw.as_bytes()).is_err());
}

#[test]
fn a_room_policy_sets_only_what_it_names() {
    let policy: crate::api::RoomPolicy = serde_json::from_str(r#"{"approval":false}"#).unwrap();
    assert_eq!(policy, crate::api::RoomPolicy { approval: false, ..crate::api::RoomPolicy::default() });
}
