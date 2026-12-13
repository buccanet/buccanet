//! Entering a room once an admin approved: the Welcome opens the group, the room takes its
//! policy and first seq, and the joiner's timeline opens with the line of its arrival.

use buccanet_protocol::api::RequestStatus;
use buccanet_protocol::crypto::random;

use crate::client::Inner;
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::joining::crypto_error;
use crate::processing::{Action, Outcome, reconcile};
use crate::room_state::RoomState;
use crate::state::OwnRequest;
use crate::system::SystemEvent;
use crate::trust::{key_change, pin_new};

/// Joins from the Welcome of an approved request.
pub(crate) fn welcomed(inner: &mut Inner, own: &OwnRequest, status: RequestStatus) -> Outcome {
    let room_id = own.room_id.clone();
    let (Some(welcome), Some(policy), Some(start_seq)) = (status.welcome, status.policy, status.start_seq) else {
        return Outcome::error(format!("room {room_id}: the approval holds no Welcome"));
    };
    if inner.state.rooms.contains_key(&room_id) {
        return Outcome::default();
    }
    let joined = match inner.mls.join(&welcome) {
        Ok(joined) => joined,
        Err(error) => return Outcome::error(format!("joining room {room_id}: {error}")),
    };
    if let Some(changed) = key_change(&inner.state.pins, &joined.members) {
        let message = format!("refused room {room_id}: {} presents a signing key that differs from the one first seen", changed.device_id);
        let _ = inner.mls.delete_group(&joined.group_id);
        return Outcome::error(message);
    }
    pin_new(&mut inner.state.pins, &joined.members);
    let post_limit = status.post_limit;
    let room = match joined_room(inner, &room_id, Arrival { policy, start_seq, post_limit }, joined) {
        Ok(room) => room,
        Err(error) => return Outcome::error(format!("joining room {room_id}: {error}")),
    };
    let room = RoomState { title: own.title.clone(), ..room };
    inner.state.rooms.insert(room_id.clone(), room);
    reconcile(inner, &room_id);
    note_own_arrival(inner, &room_id);
    let info = inner.room(&room_id).map(RoomState::info);
    let events = info.into_iter().map(|room| ClientEvent::JoinedRoom { room }).collect();
    Outcome { events, actions: arrival_actions(inner, &room_id) }
}

/// Opens the joiner's timeline with the line of its own arrival, after the history it receives,
/// as the members see it. A direct chat or a devices room shows no arrival.
fn note_own_arrival(inner: &mut Inner, room_id: &str) {
    let device_id = inner.state.identity.device_id.clone();
    let Some(name) = inner.state.profiles.get(&device_id).map(|profile| profile.name.clone()) else { return };
    if let Some(room) = inner.state.rooms.get_mut(room_id).filter(|room| room.kind.is_none()) {
        room.note(room.start_seq.saturating_sub(1), SystemEvent::MemberJoined { device_id, name });
    }
}

/// What a device does in a room it just joined: follow it, introduce itself, and read the room's
/// view. In a direct chat it introduces itself once the commit that makes it an admin lands.
fn arrival_actions(inner: &Inner, room_id: &str) -> Vec<Action> {
    let introduce = inner.state.rooms.get(room_id).is_some_and(|room| !room.awaits_promotion());
    let follow = Action::Follow { room_id: room_id.into() };
    let announce = introduce.then(|| Action::AnnounceProfile { room_id: room_id.into() });
    [Some(follow), announce, Some(Action::RefreshRoom { room_id: room_id.into() })].into_iter().flatten().collect()
}

/// What an approval says of the room a device enters.
struct Arrival {
    policy: buccanet_protocol::api::RoomPolicy,
    start_seq: u64,
    post_limit: Option<u32>,
}

fn joined_room(inner: &Inner, room_id: &str, arrival: Arrival, joined: crate::mls::Joined) -> Result<RoomState, SdkError> {
    let Arrival { policy, start_seq, post_limit } = arrival;
    let limits = inner.relay_keys()?.limits;
    Ok(RoomState {
        room_id: room_id.to_string(),
        epoch: inner.mls.epoch(&joined.group_id)?,
        access: inner.mls.access(&joined.group_id)?,
        member_secret: random(32).map_err(crypto_error)?,
        group_id: joined.group_id,
        title: None,
        policy,
        admin: false,
        start_seq,
        last_seq: start_seq.saturating_sub(1),
        read_seq: 0,
        members: Vec::new(),
        messages: Vec::new(),
        pending: Vec::new(),
        opened: Vec::new(),
        history_imported: false,
        listed: false,
        settings_in_group: false,
        post_limit: post_limit.unwrap_or(limits.post),
        rules: None,
        admin_id: joined.welcomer,
        admins: Vec::new(),
        sealed: 0,
        announced: 0,
        carded: 0,
        photo_announced: 0,
        kind: None,
        expected: Vec::new(),
        peer: None,
        admin_key: None,
        admin_keys: Default::default(),
        admin_key_unregistered: false,
        agent_run: 0,
        pending_commit: None,
        notifications: Default::default(),
        notifications_chosen: false,
        silenced: Default::default(),
        activity_ms: crate::time::now_ms(),
        outbox: Vec::new(),
        positions: Default::default(),
        position_steps: Default::default(),
        draft: None,
        draft_reply: None,
        changes: Vec::new(),
        marks: Default::default(),
        prefs: Default::default(),
        media: Default::default(),
        details: Default::default(),
        cold: Default::default(),
        welcome_owed: false,
        stranger: false,
        peer_name: None,
        invite_links: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::{Limits, RequestState};
    use buccanet_protocol::control::RoomSettings;
    use buccanet_protocol::kind::RoomKind;
    use buccanet_protocol::log::{LogBody, LogEntry, MessageKind};

    use super::*;
    use crate::commits::tests::device;
    use crate::mls::ExpectedJoiner;
    use crate::processing::apply_entry;
    use crate::state::RelayKeys;

    const GROUP: &[u8] = b"room-group";

    fn introduces(outcome: &Outcome) -> bool {
        outcome.actions.iter().any(|action| matches!(action, Action::AnnounceProfile { .. }))
    }

    /// Bob makes a room of `kind` and lets Ada in; returns Bob's device and what Ada's Welcome brings her.
    fn let_in(ada: &mut Inner, kind: Option<&RoomKind>) -> (Inner, Outcome) {
        let bob = device("bob");
        let settings = RoomSettings::new(crate::room_state::tests::room().policy, false);
        bob.mls.create_group(GROUP, settings, kind).unwrap();
        let package = ada.mls.key_package().unwrap();
        let (_, welcome) = bob.mls.add_member(GROUP, &package, ExpectedJoiner { device_id: "ada", pinned_key: None }).unwrap();
        bob.mls.merge_pending(GROUP).unwrap();
        let limits = Limits {
            post_listed: 5,
            post: 30,
            join: 5,
            create: 5,
            bytes_per_presentation: 16_384,
            mailbox: 3,
            letter: 10,
            handle: 5,
            handle_claim: 5,
            media: 0,
        };
        ada.state.relay = Some(RelayKeys { certificate_key: Vec::new(), credential_key: Vec::new(), limits });
        let own = OwnRequest { room_id: "r".into(), request_id: "q".into(), secret: Vec::new(), title: None };
        let status = RequestStatus {
            room_id: "r".into(),
            state: RequestState::Approved,
            welcome: Some(welcome),
            policy: Some(settings.policy),
            start_seq: Some(4),
            post_limit: None,
        };
        let joined = welcomed(ada, &own, status);
        (bob, joined)
    }

    #[test]
    fn a_device_let_into_a_direct_chat_introduces_itself_once_an_admin() {
        let mut ada = device("ada");
        let kind = RoomKind::Direct { persons: ["bob person".into(), "ada person".into()] };
        let (bob, joined) = let_in(&mut ada, Some(&kind));
        assert!(matches!(joined.events.as_slice(), [ClientEvent::JoinedRoom { .. }]));
        assert!(!introduces(&joined), "a message sealed in the Welcome's epoch would meet the promotion commit at the relay");
        let settings = RoomSettings::new(crate::room_state::tests::room().policy, false);
        let promotion = bob.mls.set_control(GROUP, &["bob".into(), "ada".into()], settings).unwrap();
        let body = LogBody::Message { kind: MessageKind::Commit, mls_message: promotion, next_access_hash: None };
        let promoted = apply_entry(&mut ada, "r", LogEntry { seq: 4, epoch: 1, body });
        assert!(!promoted.events.iter().any(|event| matches!(event, ClientEvent::Error { .. })));
        assert!(ada.room("r").unwrap().admin);
        assert!(introduces(&promoted), "the device introduces itself in the epoch its promotion opened");
    }

    #[test]
    fn a_device_let_into_a_group_introduces_itself_at_once() {
        let mut ada = device("ada");
        let (_, joined) = let_in(&mut ada, None);
        assert!(introduces(&joined));
    }
}
