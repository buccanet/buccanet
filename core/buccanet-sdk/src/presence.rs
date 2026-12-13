//! Presence: while its stream is open, a device sends a heartbeat to each small room within its
//! presence audience (`privacy.rs`) at its own random moments, so the rooms of one device do not
//! speak together, and members that stop hearing it see it offline once the heartbeat window
//! (`PRESENCE_TTL_MS`) passes. A narrower audience therefore takes effect on the members' devices
//! within that window. Nothing here asks the relay for anything: heartbeats go out, and the
//! members' heartbeats come in on the stream.

use buccanet_protocol::kind::RoomKind;
use buccanet_protocol::signal::{PresenceState, SignalBody, step_text};
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use futures::future::{Either, select};

use crate::activity::Activity;
use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::privacy::Privacy;
use crate::room_state::RoomState;
use crate::time::{now_ms, sleep_ms};

/// Heartbeats go to rooms of at most this many members that are not listed: in a large public
/// room, presence would cost each member far more than it tells.
const PRESENCE_ROOM_MAX: usize = 64;
/// Rooms up to this size hear how far each device received, so senders show delivered.
const RECEIVED_ROOM_MAX: usize = 256;
/// The loop looks at the rooms again at least this often, to take the rooms joined meanwhile.
const LOOK_AGAIN_MS: u64 = 30_000;

impl Client {
    /// Sends heartbeats and expires what members stopped doing, until the stream closes and drops it.
    pub(crate) async fn keep_presence(&self, mut wake: UnboundedReceiver<()>) {
        loop {
            let now = now_ms();
            self.beat_due_rooms(now).await;
            self.expire_messages().await;
            let positions = self.tell_received(now).await;
            self.announce_expired(now);
            let next = {
                let live = self.live.lock().expect("the live state lock");
                live.next_moment(now).into_iter().chain(live.next_received(&positions)).min().unwrap_or(u64::MAX)
            };
            let wait = next.saturating_sub(now).clamp(50, LOOK_AGAIN_MS);
            if let Either::Right((None, _)) = select(Box::pin(sleep_ms(wait)), wake.next()).await {
                return;
            }
        }
    }

    async fn beat_due_rooms(&self, now: u64) {
        let (rooms, privacy) = {
            let inner = self.inner.lock().await;
            let eligible = inner.state.rooms.values().filter(|room| {
                !room.listed
                    && room.members.len() <= PRESENCE_ROOM_MAX
                    && !matches!(room.kind, Some(RoomKind::Devices { .. }))
                    && inner.hears_presence(room)
            });
            (eligible.map(|room| room.room_id.clone()).collect::<Vec<_>>(), inner.state.privacy)
        };
        let due = self.live.lock().expect("the live state lock").due_rooms(&rooms, now);
        for room_id in due {
            if let Err(error) = self.beat(&room_id, privacy, now).await {
                self.host.on_event(ClientEvent::Error { message: format!("presence in room {room_id}: {error}") });
            }
        }
    }

    /// Tells each room how far this device received, when that moved. Returns every room's
    /// position, for the loop's wait.
    async fn tell_received(&self, now: u64) -> Vec<(String, u64)> {
        let positions: Vec<(String, u64)> = {
            let inner = self.inner.lock().await;
            let eligible = inner.state.rooms.values().filter(|room| {
                !room.listed && room.members.len() <= RECEIVED_ROOM_MAX && !matches!(room.kind, Some(RoomKind::Devices { .. }))
            });
            eligible.filter(|room| room.last_seq > 0).map(|room| (room.room_id.clone(), room.last_seq)).collect()
        };
        for (room_id, seq) in &positions {
            if !self.live.lock().expect("the live state lock").received_to_send(room_id, *seq, now) {
                continue;
            }
            if let Err(error) = self.send_signal(room_id, SignalBody::Received { seq: *seq }).await {
                tracing::warn!("received in room {room_id}: {error}");
            }
        }
        positions
    }

    /// The heartbeat of a room: the presence, then while working the step, which a client from
    /// before steps drops as an unknown signal.
    async fn beat(&self, room_id: &str, privacy: Privacy, now: u64) -> Result<(), SdkError> {
        let (state, step) = {
            let live = self.live.lock().expect("the live state lock");
            (live.state(room_id, now), live.step(room_id, now))
        };
        let read_seq = if privacy.share_read { Some(self.inner.lock().await.room(room_id)?.read_seq) } else { None };
        self.send_signal(room_id, SignalBody::Presence { state, read_seq }).await?;
        match state {
            PresenceState::Working => self.send_signal(room_id, SignalBody::Step { text: step }).await,
            _ => Ok(()),
        }
    }

    fn announce_expired(&self, now: u64) {
        let expired = self.live.lock().expect("the live state lock").activities.expire(now);
        for (room_id, activity) in expired {
            self.host.on_event(ClientEvent::Activity { room_id, activity });
        }
    }

    /// Away while the person is not at the app. The rooms hear it with their next heartbeat.
    pub fn set_away(&self, away: bool) {
        self.live.lock().expect("the live state lock").set_away(away);
    }

    /// Shows this device's agent at work in a room, with no step yet, or done. The room hears it at once.
    pub async fn set_working(&self, room_id: &str, working: bool) -> Result<(), SdkError> {
        let now = now_ms();
        self.live.lock().expect("the live state lock").set_working(room_id, working, now);
        self.beat_now(room_id, now).await
    }

    /// Shows this device's agent at work in a room on `step`, such as `Drafting release notes`,
    /// for up to ten minutes or until `set_working(room_id, false)`. The step is written on one
    /// line and holds 1 to 80 characters. The room hears it at once.
    pub async fn set_step(&self, room_id: &str, step: &str) -> Result<(), SdkError> {
        let step = step_text(step).ok_or_else(|| SdkError::Invalid("a step holds 1 to 80 characters".into()))?;
        self.inner.lock().await.room(room_id)?;
        let now = now_ms();
        self.live.lock().expect("the live state lock").set_step(room_id, step, now);
        self.beat_now(room_id, now).await
    }

    /// A heartbeat to one room at once, when its members are within the presence audience.
    async fn beat_now(&self, room_id: &str, now: u64) -> Result<(), SdkError> {
        let privacy = {
            let inner = self.inner.lock().await;
            if !inner.hears_presence(inner.room(room_id)?) {
                return Ok(());
            }
            inner.state.privacy
        };
        self.beat(room_id, privacy, now).await
    }

    /// What the members of a room do now, as far as this device shares the same.
    pub fn activity(&self, room_id: &str) -> Vec<Activity> {
        self.live.lock().expect("the live state lock").activities.room(room_id, now_ms())
    }
}

impl Inner {
    /// True when a room's members are within the presence audience; with nobody, no room is.
    fn hears_presence(&self, room: &RoomState) -> bool {
        let privacy = self.state.privacy;
        privacy.shares_presence() && self.reaches(room, privacy.presence)
    }
}
