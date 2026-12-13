//! Sending and receiving signals (`buccanet_protocol::signal`): sealed under the epoch's signal
//! key, signed with this device's leaf key, posted without the device token, and checked against
//! the sender's pinned key on arrival. A signal is a courtesy: one that cannot go or does not
//! check out is dropped, and nothing else depends on it.

use buccanet_protocol::api::PostSignal;
use buccanet_protocol::signal::{self, Signal, SignalBody, SignalContent};

use crate::activity::SIGNAL_MAX_AGE_MS;
use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::privacy::Privacy;
use crate::time::now_ms;
use crate::trust::pinned_key;

/// Rooms up to this size answer a member that came back online.
const ANSWER_ROOM_MAX: usize = 32;

/// The part of a signal this device takes, given what it shares itself.
fn reciprocal(body: SignalBody, privacy: &Privacy) -> Option<SignalBody> {
    match body {
        SignalBody::Typing { .. } | SignalBody::Recording { .. } if !privacy.share_typing => None,
        SignalBody::Read { .. } if !privacy.share_read => None,
        SignalBody::Step { .. } if !privacy.shares_presence() => None,
        SignalBody::Presence { .. } if !privacy.shares_presence() && !privacy.share_read => None,
        SignalBody::Presence { read_seq, .. } if !privacy.shares_presence() => read_seq.map(|seq| SignalBody::Read { seq }),
        SignalBody::Presence { state, .. } if !privacy.share_read => Some(SignalBody::Presence { state, read_seq: None }),
        other => Some(other),
    }
}

/// A signal that opened, from a member of the room, signed with its pinned key.
fn checked(inner: &Inner, key: &[u8], room_id: &str, epoch: u64, sealed: &[u8]) -> Option<Signal> {
    let room = inner.state.rooms.get(room_id).filter(|room| room.epoch == epoch)?;
    let signal = signal::open(key, room_id, epoch, sealed).ok()?;
    let sender = &signal.content.device_id;
    if *sender == inner.state.identity.device_id || room.member(sender).is_none() {
        return None;
    }
    let pinned = pinned_key(&inner.state.pins, sender)?;
    signal.check(room_id, epoch, &pinned).ok()?;
    (now_ms().saturating_sub(signal.content.at_ms) <= SIGNAL_MAX_AGE_MS).then_some(signal)
}

impl Client {
    /// Seals `body` for the members of a room's current epoch and posts it.
    pub(crate) async fn send_signal(&self, room_id: &str, body: SignalBody) -> Result<(), SdkError> {
        let post = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let (epoch, group_id) = (room.epoch, room.group_id.clone());
            let (key, counter) = {
                let mut live = self.live.lock().expect("the live state lock");
                (live.key(room_id, epoch, || inner.mls.signals_key(&group_id))?, live.next_counter(room_id, epoch, now_ms()))
            };
            let content = SignalContent { device_id: inner.state.identity.device_id.clone(), counter, at_ms: now_ms(), body };
            let signature = inner.mls.sign(&content.signed_bytes(room_id, epoch))?;
            let sealed =
                signal::seal(&key, room_id, epoch, &Signal { content, signature }).map_err(|error| SdkError::State(error.to_string()))?;
            PostSignal { room_id: room_id.to_string(), access: room.access(), sealed }
        };
        self.relay.post_signal(&post).await
    }

    /// Takes a signal from the stream, and tells the host what changed.
    pub(crate) async fn on_signal(&self, room_id: &str, epoch: u64, sealed: &[u8]) {
        let (signal, privacy, small) = {
            let inner = self.inner.lock().await;
            let Some(room) = inner.state.rooms.get(room_id) else { return };
            let group_id = room.group_id.clone();
            let key = self.live.lock().expect("the live state lock").key(room_id, epoch, || inner.mls.signals_key(&group_id));
            let Some(signal) = key.ok().and_then(|key| checked(&inner, &key, room_id, epoch, sealed)) else { return };
            (signal, inner.state.privacy, room.members.len() <= ANSWER_ROOM_MAX)
        };
        let SignalContent { device_id, counter, body, .. } = signal.content;
        self.follow_own_read(room_id, &device_id, &body).await;
        let Some(body) = reciprocal(body, &privacy) else { return };
        let now = now_ms();
        if !self.live.lock().expect("the live state lock").fresh(room_id, epoch, &device_id, counter) {
            return;
        }
        self.heed_position(room_id, &device_id, &body).await;
        let heeded = {
            let mut live = self.live.lock().expect("the live state lock");
            let heeded = live.activities.heed(room_id, &device_id, body, now);
            if heeded.as_ref().is_some_and(|heeded| heeded.returned) && small && privacy.shares_presence() {
                live.answer_soon(room_id, now);
            }
            heeded
        };
        if let Some(heeded) = heeded {
            self.host.on_event(ClientEvent::Activity { room_id: room_id.to_string(), activity: heeded.activity });
        }
    }

    /// Reading on another device of the person counts here too: its read position moves this
    /// device's, whatever the person shares with others, so the unread count and notifications
    /// clear on every device.
    async fn follow_own_read(&self, room_id: &str, device_id: &str, body: &SignalBody) {
        let seq = match body {
            SignalBody::Read { seq } | SignalBody::Presence { read_seq: Some(seq), .. } => *seq,
            _ => return,
        };
        let info = {
            let mut inner = self.inner.lock().await;
            let Some(room) = inner.state.rooms.get_mut(room_id) else { return };
            let own = room.member(device_id).is_some_and(|member| member.own) && device_id != self.device_id();
            let seq = seq.min(room.last_seq);
            if !own || seq <= room.read_seq {
                return;
            }
            room.read_seq = seq;
            let info = room.info();
            self.persist(&inner);
            info
        };
        self.host.on_event(ClientEvent::RoomUpdated { room: info });
    }

    /// Moves a member's received and read positions from its signal. When what every other member
    /// reached moved, the room is saved and the app hears the new ticks.
    async fn heed_position(&self, room_id: &str, device_id: &str, body: &SignalBody) {
        let (received, read) = match body {
            SignalBody::Received { seq } => (*seq, 0),
            SignalBody::Read { seq } | SignalBody::Presence { read_seq: Some(seq), .. } => (0, *seq),
            _ => return,
        };
        let mut inner = self.inner.lock().await;
        let Some(room) = inner.state.rooms.get_mut(room_id) else { return };
        let before = room.reached();
        if !room.heed_position(device_id, received, read, crate::time::now_ms()) {
            return;
        }
        let Some(reached) = room.reached().filter(|reached| Some(*reached) != before) else { return };
        self.persist(&inner);
        let (delivered_seq, read_seq) = (reached.delivered_seq, reached.read_seq);
        self.host.on_event(ClientEvent::Delivery { room_id: room_id.to_string(), delivered_seq, read_seq });
    }
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::signal::PresenceState;

    use super::*;

    #[test]
    fn a_device_sees_only_what_it_shares() {
        let presence = SignalBody::Presence { state: PresenceState::Online, read_seq: Some(7) };
        let all = Privacy::default();
        assert_eq!(reciprocal(presence.clone(), &all), Some(presence.clone()));
        let no_presence = Privacy { presence: crate::privacy::Audience::Nobody, ..all };
        assert_eq!(reciprocal(presence.clone(), &no_presence), Some(SignalBody::Read { seq: 7 }));
        let step = SignalBody::Step { text: Some("Testing".into()) };
        assert_eq!(reciprocal(step.clone(), &no_presence), None);
        assert_eq!(reciprocal(step.clone(), &Privacy { share_read: false, ..all }), Some(step));
        let no_read = Privacy { share_read: false, ..all };
        assert_eq!(reciprocal(presence, &no_read), Some(SignalBody::Presence { state: PresenceState::Online, read_seq: None }));
        assert_eq!(reciprocal(SignalBody::Typing { active: true }, &Privacy { share_typing: false, ..all }), None);
        assert_eq!(reciprocal(SignalBody::Recording { active: true }, &Privacy { share_typing: false, ..all }), None);
        assert_eq!(reciprocal(SignalBody::Read { seq: 3 }, &no_read), None);
    }
}
