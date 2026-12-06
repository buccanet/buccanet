//! Commits this device makes as a room admin. The staged commit is saved with the room before it
//! goes to the relay, so a device stopped after the relay ordered it, and before the next save,
//! finds it in the room's log and merges it there. A commit the log never shows once read to its
//! end was not ordered, and the device drops it.

use buccanet_protocol::api::{Accepted, AdminAction, Sync};
use buccanet_protocol::certificate::DeviceCertificate;
use buccanet_protocol::crypto::sha256;
use buccanet_protocol::log::LogEntry;
use serde::{Deserialize, Serialize};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::mls::Leaf;
use crate::processing::{Action, Outcome, admin_duties, apply_entry, next_epoch, reconcile};
use crate::profiles;
use crate::trust::pin_new;

/// A commit of this device the relay may have ordered, saved before it was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingCommit {
    /// The SHA-256 of the commit as sent, which the room's log carries unchanged.
    #[serde(with = "buccanet_protocol::b64")]
    pub hash: Vec<u8>,
    /// The join request the commit approves, when it adds a member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

impl PendingCommit {
    pub fn of(commit: &[u8], request_id: Option<String>) -> Self {
        Self { hash: sha256(commit), request_id }
    }
}

impl Client {
    /// Saves the staged commit with its room, sends it as an admin request, and merges it once
    /// the relay ordered it. A refusal drops it. Without an answer it stays pending, and the
    /// room's log decides at the next read. Returns what the merge tells the host, the room as
    /// the commit left it, for the caller to deliver once it releases the lock.
    pub(crate) async fn post_commit(
        &self,
        inner: &mut Inner,
        room_id: &str,
        pending: PendingCommit,
        action: AdminAction,
    ) -> Result<Outcome, SdkError> {
        inner.room_mut(room_id)?.pending_commit = Some(pending);
        self.persist(inner);
        match self.signed_request::<Accepted>(inner, room_id, action).await {
            Ok(accepted) => {
                let mut outcome = self.read_before(inner, room_id, accepted.seq).await?;
                let (_, merged) = merge_own(inner, room_id, None)?;
                outcome.events.extend(merged.events);
                outcome.actions.extend(merged.actions);
                let room = inner.room_mut(room_id)?;
                room.last_seq = room.last_seq.max(accepted.seq);
                self.persist(inner);
                Ok(outcome)
            }
            Err(error @ SdkError::Network(_)) => Err(error),
            Err(error) => {
                discard(inner, room_id)?;
                self.persist(inner);
                Err(error)
            }
        }
    }

    /// Applies the room's entries the relay ordered before `seq`, the seq of this device's commit,
    /// that this device has not read: messages other members sealed in the epoch the commit
    /// closes, which the group no longer opens once the commit is merged. A read that fails leaves
    /// the commit pending, for the next read of the log to merge.
    async fn read_before(&self, inner: &mut Inner, room_id: &str, seq: u64) -> Result<Outcome, SdkError> {
        let mut outcome = Outcome::default();
        while inner.room(room_id)?.last_seq + 1 < seq {
            let page = self.relay.sync(&Sync { rooms: vec![inner.room(room_id)?.unread()] }).await?;
            let entries: Vec<LogEntry> = page.rooms.into_iter().flat_map(|room| room.entries).filter(|entry| entry.seq < seq).collect();
            if entries.is_empty() {
                break;
            }
            for entry in entries {
                let applied = apply_entry(inner, room_id, entry);
                outcome.events.extend(applied.events);
                outcome.actions.extend(applied.actions);
            }
        }
        Ok(outcome)
    }

    /// Drops the commits still pending once every room's log was read to its end: the relay
    /// never ordered them.
    pub(crate) async fn settle_commits(&self) {
        let mut inner = self.inner.lock().await;
        let unsettled: Vec<String> =
            inner.state.rooms.values().filter(|room| room.pending_commit.is_some()).map(|room| room.room_id.clone()).collect();
        if unsettled.is_empty() {
            return;
        }
        for room_id in unsettled {
            if let Err(error) = discard(&mut inner, &room_id) {
                self.host.on_event(ClientEvent::Error { message: format!("room {room_id}: pending commit not dropped, {error}") });
            }
        }
        self.persist(&inner);
    }
}

/// Merges this device's pending commit in a room, once the relay ordered it, and moves the room to
/// the epoch it opens. Returns the certificate of the member it admitted, if it approved a request.
pub fn merge_own(inner: &mut Inner, room_id: &str, announced: Option<Vec<u8>>) -> Result<(Option<DeviceCertificate>, Outcome), SdkError> {
    let room = inner.room_mut(room_id)?;
    let request_id = room.pending_commit.take().and_then(|pending| pending.request_id);
    let group_id = room.group_id.clone();
    inner.mls.merge_pending(&group_id)?;
    let leaves = inner.mls.members(&group_id)?;
    pin_new(&mut inner.state.pins, &leaves);
    let admitted = match request_id {
        Some(request_id) => admit(inner, room_id, &request_id, &leaves)?,
        None => None,
    };
    let moved = next_epoch(inner, room_id, announced);
    let mut outcome = reconcile(inner, room_id);
    if let Err(message) = moved {
        outcome.events.push(ClientEvent::Error { message });
    }
    Ok((admitted, outcome))
}

/// Closes the join request an ordered commit approved, and keeps the joiner's profile.
fn admit(inner: &mut Inner, room_id: &str, request_id: &str, leaves: &[Leaf]) -> Result<Option<DeviceCertificate>, SdkError> {
    let room = inner.room_mut(room_id)?;
    let opened = room.opened.iter().position(|opened| opened.request_id == request_id).map(|index| room.opened.remove(index));
    room.pending.retain(|pending| pending.request_id != request_id);
    let Some(opened) = opened else { return Ok(None) };
    let held = &mut *inner;
    profiles::adopt(&held.mls, &mut held.state.profiles, leaves, vec![opened.payload.profile]);
    Ok(Some(opened.payload.certificate))
}

/// The room's log shows this device's pending commit: the relay ordered it, so it is merged now,
/// and a member it admitted is welcomed as an approval does.
pub fn own_commit(inner: &mut Inner, room_id: &str, bytes: &[u8], announced: Option<Vec<u8>>) -> Option<Outcome> {
    let pending = inner.state.rooms.get(room_id)?.pending_commit.as_ref()?;
    if pending.hash != sha256(bytes) {
        return None;
    }
    let (admitted, mut outcome) = match merge_own(inner, room_id, announced) {
        Ok(merged) => merged,
        Err(error) => return Some(Outcome::error(format!("room {room_id}: {error}"))),
    };
    outcome.actions.extend([Action::Follow { room_id: room_id.into() }, Action::RefreshRoom { room_id: room_id.into() }]);
    outcome.actions.extend(admin_duties(inner, room_id));
    if let Some(certificate) = admitted {
        outcome.actions.push(Action::Admitted { room_id: room_id.into(), certificate });
    }
    Some(outcome)
}

/// Drops a room's pending commit; the group stays at its epoch.
fn discard(inner: &mut Inner, room_id: &str) -> Result<(), SdkError> {
    let room = inner.room_mut(room_id)?;
    room.pending_commit = None;
    let group_id = room.group_id.clone();
    inner.mls.clear_pending(&group_id)
}

#[cfg(test)]
pub(crate) mod tests {
    use buccanet_protocol::access::access_hash;
    use buccanet_protocol::api::DeviceKind;
    use buccanet_protocol::control::RoomSettings;
    use buccanet_protocol::log::{LogBody, LogEntry, MessageKind};

    use super::*;
    use crate::mls::{ExpectedJoiner, Incoming, MlsEngine};
    use crate::processing::apply_entry;
    use crate::room_state::RoomState;
    use crate::state::{Decoded, Identity, Persisted};

    const GROUP: &[u8] = b"room-group";

    /// A device that never met a relay, with no room yet.
    pub(crate) fn device(id: &str) -> Inner {
        let mls = MlsEngine::new(id, MlsEngine::new_signer().unwrap()).unwrap();
        let identity = Identity {
            device_id: id.into(),
            token: "token".into(),
            name: id.into(),
            kind: DeviceKind::Human,
            relay_url: "https://relay.test".into(),
            public_key: mls.public_key(),
        };
        Inner { state: Persisted::new(identity), mls, stream_id: None, deleted: false }
    }

    /// Ada's device, admin of a room at epoch 0.
    fn admin() -> Inner {
        let mut ada = device("ada");
        let policy = crate::room_state::tests::room().policy;
        ada.mls.create_group(GROUP, RoomSettings { policy, listed: false }, None).unwrap();
        let room = RoomState {
            group_id: GROUP.to_vec(),
            admin: true,
            admin_id: "ada".into(),
            admins: vec!["ada".into()],
            access: ada.mls.access(GROUP).unwrap(),
            ..crate::room_state::tests::room()
        };
        ada.state.rooms.insert(room.room_id.clone(), room);
        ada
    }

    /// The device as the host saved it, then started again from that blob.
    fn restarted(inner: &Inner) -> Inner {
        let saved = inner.state.encode(inner.mls.snapshot().unwrap()).unwrap();
        let Decoded::Current(state, snapshot) = Persisted::decode(&saved).unwrap() else { panic!("a current state") };
        let mls = MlsEngine::restore(&state.identity.device_id, &state.identity.public_key, snapshot).unwrap();
        Inner { state: *state, mls, stream_id: None, deleted: false }
    }

    /// Ada stages the addition of Bob and saves it as `post_commit` does before sending.
    fn staged_addition(ada: &mut Inner, bob: &Inner) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let package = bob.mls.key_package().unwrap();
        let (commit, welcome) = ada.mls.add_member(GROUP, &package, ExpectedJoiner { device_id: "bob", pinned_key: None }).unwrap();
        let announced = access_hash(&ada.mls.pending_access(GROUP).unwrap());
        ada.room_mut("r").unwrap().pending_commit = Some(PendingCommit::of(&commit, None));
        (commit, welcome, announced)
    }

    #[test]
    fn a_commit_ordered_while_the_device_was_stopped_is_merged_from_the_log() {
        let (mut ada, bob) = (admin(), device("bob"));
        let (commit, welcome, announced) = staged_addition(&mut ada, &bob);
        // The relay orders the commit, and the device stops before it saves the merge.
        let mut ada = restarted(&ada);
        assert_eq!(ada.mls.epoch(GROUP).unwrap(), 0);
        let entry = LogEntry {
            seq: 1,
            epoch: 0,
            body: LogBody::Message { kind: MessageKind::Commit, mls_message: commit, next_access_hash: Some(announced) },
        };
        let outcome = apply_entry(&mut ada, "r", entry);
        assert!(!outcome.events.iter().any(|event| matches!(event, ClientEvent::Error { .. })));
        let room = ada.room("r").unwrap();
        assert_eq!((room.epoch, room.pending_commit.is_none()), (1, true));
        assert!(room.members.iter().any(|member| member.device_id == "bob"));
        // Bob joins the epoch Ada reached, and reads what she sends there.
        bob.mls.join(&welcome).unwrap();
        let sealed = ada.mls.encrypt(GROUP, b"hello").unwrap();
        let Incoming::Application { plaintext, .. } = bob.mls.process(GROUP, &sealed).unwrap() else { panic!("a message") };
        assert_eq!(plaintext, b"hello");
    }

    #[test]
    fn a_commit_the_log_never_shows_is_dropped_and_the_room_stays_usable() {
        let (mut ada, bob) = (admin(), device("bob"));
        staged_addition(&mut ada, &bob);
        let mut ada = restarted(&ada);
        assert!(ada.mls.pending_access(GROUP).is_ok(), "the saved state holds the staged commit");
        discard(&mut ada, "r").unwrap();
        assert!(ada.room("r").unwrap().pending_commit.is_none());
        assert!(ada.mls.pending_access(GROUP).is_err());
        assert_eq!(ada.mls.epoch(GROUP).unwrap(), 0);
        assert!(ada.mls.encrypt(GROUP, b"hello").is_ok());
    }
}
