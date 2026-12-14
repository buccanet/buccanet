//! What a decrypted envelope changes in a room: texts, the admins' title and rules, the history
//! a new member receives, profiles, photos, admin keys, a handed admin key and members leaving.

use std::collections::BTreeSet;

use buccanet_protocol::api::AdminKey;
use buccanet_protocol::envelope::{Envelope, RoomRules, SharedMessage};
use buccanet_protocol::media::Attachment;
use buccanet_protocol::message::TextMessage;
use buccanet_protocol::person::PersonCard;
use buccanet_protocol::profile::Profile;

use crate::changes::Change;
use crate::client::Inner;
use crate::events::{ChatMessage, ClientEvent, Quote, SharedContact};
use crate::gatherings::{EventView, PollView};
use crate::handover::on_handover;
use crate::media::{AttachmentView, TransferState};
use crate::processing::{Action, Outcome, author, on_leaving, reconcile};
use crate::profiles;
use crate::room_details::on_room_meta;
use crate::room_state::RoomState;
use crate::rules;

pub fn on_envelope(inner: &mut Inner, room_id: &str, seq: u64, sender: String, plaintext: &[u8]) -> Outcome {
    let Ok(envelope) = Envelope::decode(plaintext) else { return Outcome::default() };
    match envelope {
        Envelope::Profiles(profiles) => on_profiles(inner, room_id, profiles),
        Envelope::AdminKeys(key) => on_admin_keys(inner, room_id, &sender, key),
        Envelope::AdminHandover(handover) => on_handover(inner, room_id, &sender, handover),
        Envelope::Leaving => on_leaving(inner, room_id, seq, &sender),
        Envelope::Cards(cards) => on_cards(inner, room_id, cards),
        Envelope::Devices(message) => on_devices(inner, room_id, sender, message),
        Envelope::Photo(photo) => inner.on_photo(room_id, photo),
        Envelope::Text(text) => on_text(inner, Posted { room_id, seq, sender }, *text),
        Envelope::Chunk(chunk) => inner.on_chunk(room_id, &sender, chunk),
        Envelope::RoomMeta { .. } | Envelope::RoomPhoto { .. } => match inner.state.rooms.get_mut(room_id) {
            Some(room) if room.is_admin(&sender) => on_room_meta(room, seq, envelope),
            _ => Outcome::default(),
        },
        Envelope::Edit(_)
        | Envelope::Deletion(_)
        | Envelope::Reaction(_)
        | Envelope::Pin(_)
        | Envelope::Vote(_)
        | Envelope::PollClose(_)
        | Envelope::Rsvp(_)
        | Envelope::EventUpdate(_) => on_change(inner, Posted { room_id, seq, sender }, envelope),
        Envelope::Unknown { kind, fallback: Some(fallback) } => on_unsupported(inner, Posted { room_id, seq, sender }, &kind, fallback),
        other => on_room_content(inner, room_id, sender, other),
    }
}

/// Where and by whom an envelope was posted.
struct Posted<'a> {
    room_id: &'a str,
    seq: u64,
    sender: String,
}

/// A text from another member, within the room's agent burst.
fn on_text(inner: &mut Inner, posted: Posted, text: TextMessage) -> Outcome {
    let author = author(inner, posted.room_id, &posted.sender);
    let own = inner.own_devices().contains(&posted.sender);
    // A shared card that does not check out under the relay's key is left out.
    let certified = inner.relay_keys().map(|keys| keys.certificate_key.clone()).unwrap_or_default();
    let contact = text.contact.filter(|card| card.verify(&certified).is_ok()).map(SharedContact::of);
    let reply_to = text.reply_to.map(|reply| inner.origin_quote(Quote::carried(reply)));
    let Some(room) = inner.state.rooms.get_mut(posted.room_id) else { return Outcome::default() };
    if !room.may_write(&posted.sender) || !room.within_burst(author.kind) {
        return Outcome::default();
    }
    let message = ChatMessage {
        room_id: posted.room_id.into(),
        id: room.free_message_id(text.id, posted.seq),
        seq: posted.seq,
        mentions_all: text.mentions_all && room.is_admin(&posted.sender),
        sender_device_id: posted.sender,
        author_name: author.name,
        author_kind: author.kind,
        text: text.text,
        at: text.at,
        own,
        mentions: text.mentions.into_iter().filter(|device_id| room.member(device_id).is_some()).collect(),
        reply_to,
        forwarded: text.forwarded,
        attachments: text.attachments.iter().map(|attachment| AttachmentView::of(attachment, TransferState::Downloading)).collect(),
        poll: text.poll.as_ref().map(PollView::of),
        event: text.event.as_ref().map(EventView::of),
        expires_at_ms: room.expiry_from(crate::time::now_ms()),
        link_preview: text.link_preview,
        contact,
        ..ChatMessage::default()
    };
    room.store_message(message.clone());
    keep_text(inner, message, &text.attachments)
}

/// After a text is stored: the attachments to fetch, the text as apps show it, and the changes
/// that waited for it.
fn keep_text(inner: &mut Inner, message: ChatMessage, attachments: &[Attachment]) -> Outcome {
    let room_id = message.room_id.as_str();
    let actions = inner.expect_attachments(room_id, &message.id, &message.sender_device_id, attachments);
    let Some(room) = inner.state.rooms.get(room_id) else { return Outcome::default() };
    let shown = room.view(&message, room.reached());
    let mut outcome = Outcome { events: vec![ClientEvent::Message { message: shown }], actions };
    outcome.events.extend(inner.adopt_orphans(room_id, &message.id).events);
    outcome
}

/// A kind of message this version does not know, shown by the text its sender wrote for it.
fn on_unsupported(inner: &mut Inner, posted: Posted, kind: &str, fallback: String) -> Outcome {
    let author = author(inner, posted.room_id, &posted.sender);
    let own = inner.own_devices().contains(&posted.sender);
    let Some(room) = inner.state.rooms.get_mut(posted.room_id) else { return Outcome::default() };
    tracing::debug!("room {}: a {kind} shown by its fallback text", posted.room_id);
    let message = ChatMessage {
        room_id: posted.room_id.into(),
        id: buccanet_protocol::message::log_message_id(posted.seq),
        seq: posted.seq,
        sender_device_id: posted.sender,
        author_name: author.name,
        author_kind: author.kind,
        text: fallback,
        at: crate::time::now_iso(),
        own,
        unsupported: true,
        expires_at_ms: room.expiry_from(crate::time::now_ms()),
        ..ChatMessage::default()
    };
    room.store_message(message.clone());
    Outcome::event(ClientEvent::Message { message: room.view(&message, room.reached()) })
}

/// An edit, deletion, reaction or pin from a member (`changes.rs`).
fn on_change(inner: &mut Inner, posted: Posted, envelope: Envelope) -> Outcome {
    let Some(change) = Change::from_envelope(envelope) else { return Outcome::default() };
    let pin = matches!(change, Change::Pin(_));
    let mut outcome = inner.on_change(posted.room_id, posted.seq, &posted.sender, change);
    if pin
        && !outcome.events.is_empty()
        && let Some(room) = inner.state.rooms.get(posted.room_id)
    {
        outcome.events.push(ClientEvent::RoomUpdated { room: room.info() });
    }
    outcome
}

/// The room's title and rules from an admin, and the history the admin who let this device in shares.
fn on_room_content(inner: &mut Inner, room_id: &str, sender: String, envelope: Envelope) -> Outcome {
    let me = inner.state.identity.device_id.clone();
    let author = author(inner, room_id, &sender);
    let own = inner.own_devices();
    let Some(room) = inner.state.rooms.get_mut(room_id) else { return Outcome::default() };
    match envelope {
        Envelope::RoomRules(rules) if room.is_admin(&sender) && rules::replaces(room.rules.as_ref(), &rules) => {
            room.rules = Some(rules);
            Outcome::event(ClientEvent::RoomUpdated { room: room.info() })
        }
        Envelope::HistoryShare { title, rules, messages, description, photo, .. }
            if sender != me && sender == room.admin_id && !room.history_imported =>
        {
            let mut outcome = import_history(room, &author.name, &own, SharedHistory { title, rules, messages, description, photo });
            outcome.events.extend(inner.requote_in(room_id));
            outcome
        }
        _ => Outcome::default(),
    }
}

/// Keeps the profiles that the room's tree vouches for, then names the members from them.
fn on_profiles(inner: &mut Inner, room_id: &str, incoming: Vec<Profile>) -> Outcome {
    let Some(group_id) = inner.state.rooms.get(room_id).map(|room| room.group_id.clone()) else { return Outcome::default() };
    let leaves = match inner.mls.members(&group_id) {
        Ok(leaves) => leaves,
        Err(error) => return Outcome::error(format!("room {room_id}: {error}")),
    };
    let named: Vec<String> = incoming.iter().map(|profile| profile.device_id.clone()).collect();
    if !profiles::adopt(&inner.mls, &mut inner.state.profiles, &leaves, incoming) {
        return Outcome::default();
    }
    let mut outcome = reconcile(inner, room_id);
    if let Some(room) = inner.state.rooms.get(room_id) {
        outcome.events.extend(room.notes_about(&named).into_iter().map(|message| ClientEvent::MessageUpdated { message }));
    }
    // The person's devices are named by the profiles they share in their devices room.
    if inner.devices_room().as_deref() == Some(room_id) {
        outcome.events.push(ClientEvent::DevicesUpdated { devices: inner.device_list() });
    }
    outcome
}

/// An admin's keys for the room: kept to retire them when the admin leaves, and registered with
/// the relay by the other admins, since the relay takes a new key only from a known one.
fn on_admin_keys(inner: &mut Inner, room_id: &str, sender: &str, key: AdminKey) -> Outcome {
    let me = inner.state.identity.device_id.clone();
    let Some(room) = inner.state.rooms.get_mut(room_id) else { return Outcome::default() };
    if !room.is_admin(sender) {
        return Outcome::default();
    }
    room.admin_keys.insert(sender.to_string(), key.clone());
    let actions = if room.admin && sender != me { vec![Action::RegisterAdminKey { room_id: room_id.into(), key }] } else { Vec::new() };
    Outcome { events: Vec::new(), actions }
}

/// What the admin who let this device in shares with it.
struct SharedHistory {
    title: Option<String>,
    rules: Option<RoomRules>,
    messages: Vec<SharedMessage>,
    description: Option<String>,
    photo: Vec<u8>,
}

fn import_history(room: &mut RoomState, shared_by: &str, own: &BTreeSet<String>, share: SharedHistory) -> Outcome {
    if let Some(rules) = share.rules.filter(|rules| rules::replaces(room.rules.as_ref(), rules)) {
        room.rules = Some(rules);
    }
    let before_join: Vec<_> = share.messages.into_iter().filter(|message| message.seq < room.start_seq).collect();
    let count = before_join.len() as u32;
    for shared in before_join {
        room.store_message(ChatMessage {
            room_id: room.room_id.clone(),
            seq: shared.seq,
            id: room.free_message_id(shared.id, shared.seq),
            own: own.contains(&shared.sender_device_id),
            sender_device_id: shared.sender_device_id,
            author_name: shared.author.name,
            author_kind: shared.author.kind,
            text: shared.text,
            at: shared.at,
            reply_to: shared.reply_to.map(Quote::carried),
            shared: true,
            ..ChatMessage::default()
        });
    }
    room.history_imported = true;
    // The admin's share names the room as it is now, over the name an invitation gave.
    if share.title.is_some() {
        room.title = share.title;
    }
    // What admins set before this member joined: taken as it is, with no note of a change.
    if room.details.description.is_none() {
        room.details.description = share.description;
    }
    if room.details.photo.is_empty() {
        room.details.photo = share.photo;
    }
    // A share with no earlier message only brings the title and rules: nothing to announce.
    let imported =
        (count > 0).then(|| ClientEvent::HistoryImported { room_id: room.room_id.clone(), count, shared_by: shared_by.to_string() });
    let events = imported.into_iter().chain([ClientEvent::RoomUpdated { room: room.info() }]).collect();
    Outcome { events, actions: Vec::new() }
}

/// Keeps the cards that check out, and shows which person each member is.
fn on_cards(inner: &mut Inner, room_id: &str, cards: Vec<PersonCard>) -> Outcome {
    let mut kept = false;
    for card in cards {
        kept |= inner.adopt_card(card);
    }
    if !kept {
        return Outcome::default();
    }
    reconcile(inner, room_id)
}

/// A devices message counts only in the person's devices room, from another of its devices.
fn on_devices(inner: &Inner, room_id: &str, sender: String, message: buccanet_protocol::devices::DevicesMessage) -> Outcome {
    let devices =
        inner.state.rooms.get(room_id).is_some_and(|room| matches!(room.kind, Some(buccanet_protocol::kind::RoomKind::Devices { .. })));
    if !devices || sender == inner.state.identity.device_id {
        return Outcome::default();
    }
    Outcome { events: Vec::new(), actions: vec![Action::Devices { room_id: room_id.to_string(), sender, message }] }
}
