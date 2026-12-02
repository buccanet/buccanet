//! Presence: while its stream is open, a device sends a heartbeat to each small room at its own
//! random moments, so the rooms of one device do not speak together, and members that stop
//! hearing it see it offline once the heartbeat window passes. Nothing here asks the relay for
//! anything: heartbeats go out, and the members' heartbeats come in on the stream.

use buccanet_protocol::kind::RoomKind;
use buccanet_protocol::signal::SignalBody;
use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use futures::future::{Either, select};

use crate::activity::Activity;
use crate::client::Client;
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::state::Privacy;
use crate::time::{now_ms, sleep_ms};

/// Heartbeats go to rooms of at most this many members that are not listed: in a large public
/// room, presence would cost each member far more than it tells.
const PRESENCE_ROOM_MAX: usize = 64;
/// The loop looks at the rooms again at least this often, to take the rooms joined meanwhile.
const LOOK_AGAIN_MS: u64 = 30_000;

impl Client {
    /// Sends heartbeats and expires what members stopped doing, until the stream closes and drops it.
    pub(crate) async fn keep_presence(&self, mut wake: UnboundedReceiver<()>) {
        loop {
            let now = now_ms();
            self.beat_due_rooms(now).await;
            self.announce_expired(now);
            let next = self.live.lock().expect("the live state lock").next_moment(now).unwrap_or(u64::MAX);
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
                !room.listed && room.members.len() <= PRESENCE_ROOM_MAX && !matches!(room.kind, Some(RoomKind::Devices { .. }))
            });
            (eligible.map(|room| room.room_id.clone()).collect::<Vec<_>>(), inner.state.privacy)
        };
        let rooms = if privacy.share_presence { rooms } else { Vec::new() };
        let due = self.live.lock().expect("the live state lock").due_rooms(&rooms, now);
        for room_id in due {
            if let Err(error) = self.beat(&room_id, privacy, now).await {
                self.host.on_event(ClientEvent::Error { message: format!("presence in room {room_id}: {error}") });
            }
        }
    }

    async fn beat(&self, room_id: &str, privacy: Privacy, now: u64) -> Result<(), SdkError> {
        let state = self.live.lock().expect("the live state lock").state(room_id, now);
        let read_seq = if privacy.share_read { Some(self.inner.lock().await.room(room_id)?.read_seq) } else { None };
        self.send_signal(room_id, SignalBody::Presence { state, read_seq }).await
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

    /// Shows this device's agent at work in a room, or done. The room hears it at once.
    pub async fn set_working(&self, room_id: &str, working: bool) -> Result<(), SdkError> {
        let now = now_ms();
        self.live.lock().expect("the live state lock").set_working(room_id, working, now);
        let privacy = self.inner.lock().await.state.privacy;
        if !privacy.share_presence {
            return Ok(());
        }
        self.beat(room_id, privacy, now).await
    }

    /// What the members of a room do now, as far as this device shares the same.
    pub fn activity(&self, room_id: &str) -> Vec<Activity> {
        self.live.lock().expect("the live state lock").activities.room(room_id, now_ms())
    }

    pub async fn privacy(&self) -> Privacy {
        self.inner.lock().await.state.privacy
    }

    pub async fn set_privacy(&self, privacy: Privacy) {
        let mut inner = self.inner.lock().await;
        inner.state.privacy = privacy;
        self.persist(&inner);
    }
}
