//! Applies one entry of a room's log to the device state. Pure with respect to the network:
//! what needs the relay afterwards is returned as an [`Action`].

use buccanet_protocol::access::access_hash;
use buccanet_protocol::api::AdminKey;
use buccanet_protocol::log::{LogBody, LogEntry, MessageKind};

use crate::client::Inner;
use crate::commits::own_commit;
use crate::envelopes::on_envelope;
use crate::events::{ChatMessage, ClientEvent, MemberInfo};
use crate::media_receive::ReceivedChunk;
use crate::mls::{Incoming, ReviewedCommit};
use crate::room_state::RoomState;
use crate::system::{SystemEvent, member_changes, peer_left};
use crate::trust::{Proposed, check_commit, pin_new};

#[derive(Debug, PartialEq)]
pub enum Action {
    /// Keeps a received chunk in the media store (`media_receive.rs`).
    StoreChunk(ReceivedChunk),
    /// Keeps the thumbnail a received attachment carried.
    KeepThumbnail {
        id: String,
        bytes: Vec<u8>,
    },
    /// Drops the bytes of attachments deleted for everyone.
    ForgetMedia {
        ids: Vec<String>,
    },
    Approve {
        room_id: String,
        request_id: String,
    },
    /// Commits the removal of a member who left, as a room admin.
    Remove {
        room_id: String,
        device_id: String,
    },
    RefreshRoom {
        room_id: String,
    },
    /// Announces this device's profile in a room it just joined.
    AnnounceProfile {
        room_id: String,
    },
    /// Fetches and opens the join requests waiting in a room this device administers.
    OpenRequests {
        room_id: String,
    },
    /// Registers with the relay the admin keys another admin announced.
    RegisterAdminKey {
        room_id: String,
        key: AdminKey,
    },
    /// Gives this device admin keys for a room it now administers.
    AnnounceAdminKeys {
        room_id: String,
    },
    /// Follows the room's current epoch on the live stream.
    Follow {
        room_id: String,
    },
    /// Welcomes a member that this device's commit, ordered while the device was stopped, let in.
    Admitted {
        room_id: String,
        certificate: buccanet_protocol::certificate::DeviceCertificate,
    },
    /// Sends each room what it is owed of this device's photo (`photo_sharing.rs`).
    AnnouncePhotos,
    /// Acts on what another device of the person said in their devices room.
    Devices {
        room_id: String,
        sender: String,
        message: buccanet_protocol::devices::DevicesMessage,
    },
}

#[derive(Default)]
pub struct Outcome {
    pub events: Vec<ClientEvent>,
    pub actions: Vec<Action>,
}

impl Outcome {
    pub fn event(event: ClientEvent) -> Self {
        Self { events: vec![event], actions: Vec::new() }
    }

    pub fn error(message: String) -> Self {
        Self::event(ClientEvent::Error { message })
    }

    /// Adds what another outcome shows and asks for after this one's.
    pub fn extend(&mut self, other: Outcome) {
        self.events.extend(other.events);
        self.actions.extend(other.actions);
    }
}

/// The text a message that this device cannot decrypt shows in its place.
const UNREADABLE_TEXT: &str = "This message could not be decrypted on this device.";

/// Applies an entry after the room's last processed seq; earlier entries are replays.
pub fn apply_entry(inner: &mut Inner, room_id: &str, entry: LogEntry) -> Outcome {
    let Some(room) = inner.state.rooms.get(room_id) else { return Outcome::default() };
    if entry.seq <= room.last_seq || entry.seq < room.start_seq {
        return Outcome::default();
    }
    let outcome = match entry.body {
        LogBody::Message { kind, mls_message, next_access_hash } => {
            on_message(inner, Sealed { room_id, seq: entry.seq, kind, next_access_hash }, &mls_message)
        }
        LogBody::RequestArrived { .. } if room.admin => {
            Outcome { events: Vec::new(), actions: vec![Action::OpenRequests { room_id: room_id.into() }] }
        }
        LogBody::RequestDecided { request_id, .. } => on_decided(inner, room_id, &request_id),
        LogBody::RequestArrived { .. } | LogBody::Unknown => Outcome::default(),
    };
    if let Some(room) = inner.state.rooms.get_mut(room_id) {
        room.last_seq = room.last_seq.max(entry.seq);
    }
    outcome
}

/// What the log says about a sealed message, before it is opened.
struct Sealed<'a> {
    room_id: &'a str,
    seq: u64,
    kind: MessageKind,
    next_access_hash: Option<Vec<u8>>,
}

fn on_message(inner: &mut Inner, sealed: Sealed, bytes: &[u8]) -> Outcome {
    let Some(group_id) = inner.state.rooms.get(sealed.room_id).map(|room| room.group_id.clone()) else { return Outcome::default() };
    if let Some(outcome) = own_commit(inner, sealed.room_id, bytes, sealed.next_access_hash.clone()) {
        return outcome;
    }
    match inner.mls.process(&group_id, bytes) {
        Ok(Incoming::Application { sender, plaintext }) => on_envelope(inner, sealed.room_id, sealed.seq, sender, &plaintext),
        Ok(Incoming::Commit(commit)) => on_commit(inner, sealed.room_id, commit, sealed.next_access_hash),
        Ok(Incoming::Own | Incoming::Ignored) => Outcome::default(),
        Err(error) => unreadable(inner, &sealed, format!("room {} seq {}: {error}", sealed.room_id, sealed.seq)),
    }
}

/// A message this device could not open: an application message keeps its place in the
/// conversation, marked unreadable, so nobody mistakes it for one that was never sent. Its
/// author is unknown, since only the sealed content names it.
fn unreadable(inner: &mut Inner, sealed: &Sealed, error: String) -> Outcome {
    let mut outcome = Outcome::error(error);
    let Some(room) = inner.state.rooms.get_mut(sealed.room_id) else { return outcome };
    if sealed.kind != MessageKind::Application {
        return outcome;
    }
    let message = ChatMessage {
        room_id: sealed.room_id.into(),
        id: buccanet_protocol::message::log_message_id(sealed.seq),
        seq: sealed.seq,
        sender_device_id: String::new(),
        author_name: "Unknown member".into(),
        author_kind: buccanet_protocol::api::DeviceKind::Agent,
        text: UNREADABLE_TEXT.into(),
        at: crate::time::now_iso(),
        own: false,
        shared: false,
        mentions: Vec::new(),
        unreadable: true,
        ..ChatMessage::default()
    };
    room.store_message(message.clone());
    outcome.events.push(ClientEvent::Message { message });
    outcome
}

/// Applies a commit only when a room admin made it and what it changes checks out, then moves
/// to the epoch it opens and checks that epoch's token against the hash the committer sent.
fn on_commit(inner: &mut Inner, room_id: &str, commit: ReviewedCommit, next_access_hash: Option<Vec<u8>>) -> Outcome {
    let Some(room) = inner.state.rooms.get(room_id) else { return Outcome::default() };
    let group_id = room.group_id.clone();
    let admins = commit.control.as_ref().map(|control| control.admins.as_slice());
    let proposed = Proposed {
        committer: &commit.committer,
        added: &commit.added,
        removed: &commit.removed,
        admins,
        changes_kind: commit.changes_kind,
    };
    let checked = inner
        .mls
        .members(&group_id)
        .map_err(|error| error.to_string())
        .and_then(|current| check_commit(proposed, &room.admins, &current, &inner.state.pins));
    if let Err(reason) = checked {
        return Outcome::error(format!("room {room_id}: commit refused, {reason}"));
    }
    let (self_removed, added, awaited) = (commit.self_removed, commit.added.clone(), room.awaits_promotion());
    if let Err(error) = inner.mls.merge_commit(&group_id, commit) {
        return Outcome::error(format!("room {room_id}: {error}"));
    }
    // The relay ordered this commit in place of any of this device's at the same epoch, whose
    // staged copy the merge dropped.
    if let Some(room) = inner.state.rooms.get_mut(room_id) {
        room.pending_commit = None;
    }
    if self_removed {
        return left(inner, room_id);
    }
    pin_new(&mut inner.state.pins, &added);
    let mut outcome = match next_epoch(inner, room_id, next_access_hash) {
        Ok(()) => reconcile(inner, room_id),
        Err(message) => Outcome::error(message),
    };
    outcome.actions.extend(after_commit(inner, room_id, awaited));
    outcome
}

/// What a merged commit calls for: following the room's new epoch, reading its view, the
/// introduction a device that just became an admin of a direct chat held back, and admin duties.
fn after_commit(inner: &Inner, room_id: &str, awaited_promotion: bool) -> Vec<Action> {
    let promoted = awaited_promotion && inner.state.rooms.get(room_id).is_some_and(|room| !room.awaits_promotion());
    let mut actions = vec![Action::Follow { room_id: room_id.into() }, Action::RefreshRoom { room_id: room_id.into() }];
    if promoted {
        actions.push(Action::AnnounceProfile { room_id: room_id.into() });
    }
    actions.extend(admin_duties(inner, room_id));
    actions
}

/// Takes the token of the epoch a merged commit opened.
pub fn next_epoch(inner: &mut Inner, room_id: &str, announced: Option<Vec<u8>>) -> Result<(), String> {
    let group_id = inner.room(room_id).map_err(|error| error.to_string())?.group_id.clone();
    let (epoch, access) = inner
        .mls
        .epoch(&group_id)
        .and_then(|epoch| Ok((epoch, inner.mls.access(&group_id)?)))
        .map_err(|error| format!("room {room_id}: {error}"))?;
    let room = inner.room_mut(room_id).map_err(|error| error.to_string())?;
    if room.epoch != epoch {
        // MLS starts each sender's message keys over in a new epoch, so the stale tags count from zero too: a copy
        // restored from an earlier epoch repeats the live device's counts here and the relay refuses it.
        room.sealed = 0;
    }
    room.epoch = epoch;
    room.access = access;
    match announced {
        Some(hash) if hash != access_hash(&room.access) => {
            Err(format!("room {room_id}: the relay's access hash for epoch {epoch} does not match the room's; its admins must check it"))
        }
        _ => Ok(()),
    }
}

/// What this device owes the room as an admin: its admin keys once it becomes one.
pub fn admin_duties(inner: &Inner, room_id: &str) -> Vec<Action> {
    match inner.state.rooms.get(room_id) {
        Some(room) if room.admin && room.admin_key.is_none() => vec![Action::AnnounceAdminKeys { room_id: room_id.into() }],
        _ => Vec::new(),
    }
}

/// Rebuilds a room's members and admins from its MLS group and the members' profiles, and asks
/// for this device's photo where the change moved what the room is owed.
pub fn reconcile(inner: &mut Inner, room_id: &str) -> Outcome {
    let Some(group_id) = inner.state.rooms.get(room_id).map(|room| room.group_id.clone()) else { return Outcome::default() };
    let read = inner.mls.members(&group_id).and_then(|leaves| Ok((leaves, inner.mls.control(&group_id)?, inner.mls.kind(&group_id)?)));
    let (leaves, control, kind) = match read {
        Ok(read) => read,
        Err(error) => return Outcome::error(format!("room {room_id}: {error}")),
    };
    let me = inner.state.identity.device_id.clone();
    let own_person = inner.own_person_id();
    let persons = inner.known_persons();
    let defaults = inner.state.prefs.notification_defaults();
    let state = &mut inner.state;
    let Some(room) = state.rooms.get_mut(room_id) else { return Outcome::default() };
    let before = room.members.clone();
    let mut changes = room.adopt_control(control, &me);
    room.adopt_kind(kind, own_person.as_deref());
    room.stranger = room.peer.as_deref().is_some_and(|peer| !state.contacts.holds(peer));
    let card = |peer: &str| {
        state.cards.get(peer).or_else(|| state.contacts.entries.get(peer).map(|entry| &entry.card)).map(|card| card.about.name.clone())
    };
    room.peer_name = room.peer.as_deref().and_then(card);
    room.reconcile_members(&leaves, &state.profiles, &persons, &state.photos);
    if !room.notifications_chosen {
        room.notifications = defaults.for_room(room);
    }
    // In a direct chat or a person's devices room, every device of the persons is an admin and
    // their new devices join by themselves: those changes are no news to show.
    if room.kind.is_none() {
        changes.extend(member_changes(&before, &room.members));
    }
    let gone = room.peer.as_deref().and_then(|peer| peer_left(&before, &room.members, peer));
    if let Some(left) = gone.filter(|_| !room.peer_left) {
        room.peer_left = true;
        changes.push(left);
    }
    let seq = room.last_seq;
    let mut events: Vec<ClientEvent> = changes.into_iter().map(|change| ClientEvent::Message { message: room.note(seq, change) }).collect();
    events.push(ClientEvent::RoomUpdated { room: room.info() });
    inner.forget_departed();
    Outcome { events, actions: inner.photo_after_members(room_id, &before) }
}

/// A request was decided, by this device or another admin: it leaves the room's waiting list,
/// and the admins' apps take its card down.
pub(crate) fn on_decided(inner: &mut Inner, room_id: &str, request_id: &str) -> Outcome {
    let Some(room) = inner.state.rooms.get_mut(room_id) else { return Outcome::default() };
    room.pending.retain(|pending| pending.request_id != request_id);
    room.opened.retain(|opened| opened.request_id != request_id);
    if !room.admin {
        return Outcome::default();
    }
    Outcome::event(ClientEvent::JoinClosed { room_id: room_id.into(), request_id: request_id.into() })
}

/// A member left: each room admin offers to take its leaf out of the group, and the first
/// removal the relay orders wins. In a direct chat the other person's last device saying it
/// leaves is the news itself: the chat shows it at once, even before a removal lands, which
/// may never come when the device left before this one's admin role was confirmed.
pub fn on_leaving(inner: &mut Inner, room_id: &str, seq: u64, sender: &str) -> Outcome {
    let me = inner.state.identity.device_id.clone();
    let Some(room) = inner.state.rooms.get_mut(room_id) else { return Outcome::default() };
    let admin = room.admin && room.member(sender).is_some();
    let actions =
        if admin && sender != me { vec![Action::Remove { room_id: room_id.into(), device_id: sender.into() }] } else { Vec::new() };
    let events = peer_said_goodbye(room, seq, sender).map(|note| vec![note, ClientEvent::RoomUpdated { room: room.info() }]);
    Outcome { events: events.unwrap_or_default(), actions }
}

/// The line a direct chat shows when the other person's last device says it leaves.
fn peer_said_goodbye(room: &mut RoomState, seq: u64, sender: &str) -> Option<ClientEvent> {
    let peer = room.peer.clone()?;
    let of_peer = |member: &&MemberInfo| member.person_id.as_deref() == Some(peer.as_str());
    let leaving = room.members.iter().find(|member| member.device_id == sender).filter(of_peer)?.clone();
    let others = room.members.iter().filter(of_peer).any(|member| member.device_id != sender);
    if room.peer_left || others {
        return None;
    }
    room.peer_left = true;
    let note = room.note(seq, SystemEvent::MemberLeft { device_id: leaving.device_id, name: leaving.name });
    Some(ClientEvent::Message { message: note })
}

pub fn left(inner: &mut Inner, room_id: &str) -> Outcome {
    let Some(room) = inner.state.rooms.remove(room_id) else { return Outcome::default() };
    // A device removed from its person's devices room is no longer that person: it starts its own.
    if matches!(room.kind, Some(buccanet_protocol::kind::RoomKind::Devices { .. })) {
        inner.state.person = None;
        if let Err(error) = inner.ensure_person() {
            tracing::warn!("person: {error}");
        }
    }
    inner.forget_departed();
    let mut outcome = Outcome::event(room.left_event());
    outcome.events.extend(inner.requote_from(room_id));
    if let Err(error) = inner.mls.delete_group(&room.group_id) {
        outcome.events.push(ClientEvent::Error { message: format!("room {room_id}: secrets not deleted, {error}") });
    }
    outcome
}

/// A member with its name, or unverified until its profile arrives.
pub fn author(inner: &Inner, room_id: &str, sender: &str) -> MemberInfo {
    inner.state.rooms.get(room_id).and_then(|room| room.member(sender).cloned()).unwrap_or_else(|| MemberInfo::unverified(sender))
}
