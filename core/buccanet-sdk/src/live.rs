//! What a device holds while it is online, beyond the rooms' logs: the signal key of each epoch,
//! the counters that order signals, its own presence, the rooms where its agent works and the step
//! it names there, when each room hears its next heartbeat, and what the members are doing. Never
//! saved.

use std::collections::HashMap;

use buccanet_protocol::signal::PresenceState;
use futures::channel::mpsc::UnboundedSender;
use rand::Rng;

use crate::activity::Activities;

/// An agent shows working for at most this long after it was set to work in a room.
const WORKING_MAX_MS: u64 = 600_000;
/// Delay of a room's first heartbeat after the stream opens, drawn per room, so the rooms of one
/// device do not all speak at once.
const FIRST_BEAT_MS: (u64, u64) = (2_000, 45_000);
/// Delay between heartbeats of a room, drawn each time.
const BEAT_MS: (u64, u64) = (45_000, 75_000);
/// A device typing says so again this often; receivers show it for a little longer.
const TYPING_EVERY_MS: u64 = 3_000;
/// A room hears this device's received position at most this often.
const RECEIVED_EVERY_MS: u64 = 2_000;
/// Delay of the answer to a member that came back online, so it learns this device's presence.
const ANSWER_MS: (u64, u64) = (1_000, 5_000);

fn drawn((low, high): (u64, u64)) -> u64 {
    rand::thread_rng().gen_range(low..high)
}

/// This device's agent at work in a room: until when, and the step it names, if any.
struct Working {
    until: u64,
    step: Option<String>,
}

#[derive(Default)]
pub struct Live {
    pub activities: Activities,
    keys: HashMap<(String, u64), Vec<u8>>,
    sent: HashMap<(String, u64), u64>,
    heard: HashMap<(String, u64, String), u64>,
    away: bool,
    working: HashMap<String, Working>,
    due: HashMap<String, u64>,
    /// When this device last said it types in each room.
    typing: HashMap<String, u64>,
    /// Wakes the heartbeat loop of the open stream when a heartbeat moves earlier.
    pub wake: Option<UnboundedSender<()>>,
    /// Wakes the outbox loop of the open stream when a message waits.
    pub outbox: Option<UnboundedSender<()>>,
    /// The received position last told to each room, and when.
    received: HashMap<String, (u64, u64)>,
    /// When each room last notified the person, for rooms set to a cadence.
    notified: HashMap<String, u64>,
}

impl Live {
    /// True when a room may notify now, `cadence_ms` after its last notification; the
    /// notification then counts.
    pub fn may_notify(&mut self, room_id: &str, cadence_ms: u64, now: u64) -> bool {
        if self.notified.get(room_id).is_some_and(|last| now < last.saturating_add(cadence_ms)) {
            return false;
        }
        self.notified.insert(room_id.to_string(), now);
        true
    }

    /// The signal key of a room's epoch, exported once.
    pub fn key<E>(&mut self, room_id: &str, epoch: u64, export: impl FnOnce() -> Result<Vec<u8>, E>) -> Result<Vec<u8>, E> {
        let slot = (room_id.to_string(), epoch);
        if let Some(key) = self.keys.get(&slot) {
            return Ok(key.clone());
        }
        let key = export()?;
        self.keys.retain(|(room, _), _| room != room_id);
        self.keys.insert(slot, key.clone());
        Ok(key)
    }

    /// The counter of this device's next signal in a room's epoch. It follows the clock in
    /// microseconds, so it keeps rising when the device starts again and the counters held in
    /// memory are gone, and it rises by one at least between two signals of the same moment.
    pub fn next_counter(&mut self, room_id: &str, epoch: u64, now: u64) -> u64 {
        let counter = self.sent.entry((room_id.to_string(), epoch)).or_insert(0);
        *counter = (*counter + 1).max(now.saturating_mul(1_000));
        *counter
    }

    /// True for a counter above every one heard from that device in that epoch, which it records.
    pub fn fresh(&mut self, room_id: &str, epoch: u64, device_id: &str, counter: u64) -> bool {
        let last = self.heard.entry((room_id.to_string(), epoch, device_id.to_string())).or_insert(0);
        if counter <= *last {
            return false;
        }
        *last = counter;
        true
    }

    pub fn set_away(&mut self, away: bool) {
        self.away = away;
    }

    /// At work in a room from `now`, with no step yet, or done.
    pub fn set_working(&mut self, room_id: &str, working: bool, now: u64) {
        if working {
            self.working.insert(room_id.to_string(), Working { until: now + WORKING_MAX_MS, step: None });
        } else {
            self.working.remove(room_id);
        }
    }

    /// At work in a room from `now` on `step`.
    pub fn set_step(&mut self, room_id: &str, step: String, now: u64) {
        self.working.insert(room_id.to_string(), Working { until: now + WORKING_MAX_MS, step: Some(step) });
    }

    /// The step this device's agent names in a room while it works there.
    pub fn step(&self, room_id: &str, now: u64) -> Option<String> {
        self.working.get(room_id).filter(|working| working.until > now).and_then(|working| working.step.clone())
    }

    /// Whether to tell a room that this device types or stopped: a start goes at most once per
    /// `TYPING_EVERY_MS` while it lasts, a stop only after a start.
    pub fn typing_to_send(&mut self, room_id: &str, active: bool, now: u64) -> bool {
        if !active {
            return self.typing.remove(room_id).is_some();
        }
        match self.typing.get(room_id) {
            Some(sent) if now.saturating_sub(*sent) < TYPING_EVERY_MS => false,
            _ => {
                self.typing.insert(room_id.to_string(), now);
                true
            }
        }
    }

    /// What this device's heartbeat in a room says.
    pub fn state(&self, room_id: &str, now: u64) -> PresenceState {
        match self.working.get(room_id) {
            Some(working) if working.until > now => PresenceState::Working,
            _ if self.away => PresenceState::Away,
            _ => PresenceState::Online,
        }
    }

    /// Keeps heartbeats for `rooms` only: a room new to the schedule gets a first beat drawn at
    /// random. Returns the rooms due by `now`, each scheduled again.
    pub fn due_rooms(&mut self, rooms: &[String], now: u64) -> Vec<String> {
        self.due.retain(|room_id, _| rooms.contains(room_id));
        for room_id in rooms {
            self.due.entry(room_id.clone()).or_insert_with(|| now + drawn(FIRST_BEAT_MS));
        }
        let due: Vec<String> = self.due.iter().filter(|(_, at)| **at <= now).map(|(room_id, _)| room_id.clone()).collect();
        for room_id in &due {
            self.due.insert(room_id.clone(), now + drawn(BEAT_MS));
        }
        due
    }

    /// Moves a room's next heartbeat to within a few seconds, for a member that came back.
    pub fn answer_soon(&mut self, room_id: &str, now: u64) {
        let soon = now + drawn(ANSWER_MS);
        if let Some(at) = self.due.get_mut(room_id) {
            *at = (*at).min(soon);
        }
        self.poke();
    }

    /// The next heartbeat or change of activity, whichever comes first.
    pub fn next_moment(&self, now: u64) -> Option<u64> {
        self.due.values().copied().chain(self.activities.next_change(now)).min()
    }

    /// Forgets the schedule when the stream closes: the next one draws fresh first beats.
    pub fn stream_closed(&mut self) {
        self.due.clear();
        self.wake = None;
        self.outbox = None;
        self.received.clear();
    }

    /// Wakes the outbox loop, when the stream is open.
    pub fn poke_outbox(&self) {
        if let Some(outbox) = &self.outbox {
            let _ = outbox.unbounded_send(());
        }
    }

    /// Wakes the heartbeat loop, as when a room received new messages to tell.
    pub fn poke(&self) {
        if let Some(wake) = &self.wake {
            let _ = wake.unbounded_send(());
        }
    }

    /// True when a room's received position `seq` should be told now: it moved, and the room
    /// heard none for `RECEIVED_EVERY_MS`. The position then counts as told.
    pub fn received_to_send(&mut self, room_id: &str, seq: u64, now: u64) -> bool {
        let told = self.received.get(room_id).copied();
        let due = told.is_none_or(|(told_seq, at)| seq > told_seq && now >= at + RECEIVED_EVERY_MS);
        if due {
            self.received.insert(room_id.to_string(), (seq, now));
        }
        due
    }

    /// When a room whose position moved may tell it next, for the heartbeat loop's wait.
    pub fn next_received(&self, positions: &[(String, u64)]) -> Option<u64> {
        positions
            .iter()
            .filter_map(|(room_id, seq)| self.received.get(room_id).filter(|(told, _)| seq > told).map(|(_, at)| at + RECEIVED_EVERY_MS))
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooms_beat_apart_and_again_within_the_window() {
        let mut live = Live::default();
        let rooms = vec!["a".to_string(), "b".to_string()];
        assert!(live.due_rooms(&rooms, 0).is_empty(), "no room speaks as the stream opens");
        let first = live.next_moment(0).unwrap();
        assert!((FIRST_BEAT_MS.0..FIRST_BEAT_MS.1).contains(&first));
        let due = live.due_rooms(&rooms, FIRST_BEAT_MS.1);
        assert_eq!(due.len(), 2);
        let next = live.next_moment(FIRST_BEAT_MS.1).unwrap();
        assert!(next >= FIRST_BEAT_MS.1 + BEAT_MS.0 && next < FIRST_BEAT_MS.1 + BEAT_MS.1);
        live.due_rooms(&rooms[..1], FIRST_BEAT_MS.1);
        assert_eq!(live.due.len(), 1, "a room this device left has no heartbeat");
    }

    #[test]
    fn counters_order_signals_per_device_and_epoch() {
        let mut live = Live::default();
        assert_eq!(live.next_counter("a", 1, 5), 5_000);
        assert_eq!(live.next_counter("a", 1, 5), 5_001);
        assert_eq!(live.next_counter("a", 2, 5), 5_000);
        let mut restarted = Live::default();
        assert!(restarted.next_counter("a", 1, 6) > 5_001, "a device started again still counts up");
        assert!(live.fresh("a", 1, "bob", 1));
        assert!(!live.fresh("a", 1, "bob", 1));
        assert!(live.fresh("a", 1, "bob", 5));
        assert!(!live.fresh("a", 1, "bob", 3));
        assert!(live.fresh("a", 2, "bob", 1));
    }

    #[test]
    fn typing_is_told_at_a_measured_pace_and_stopped_once() {
        let mut live = Live::default();
        assert!(live.typing_to_send("a", true, 0));
        assert!(!live.typing_to_send("a", true, 1_000));
        assert!(live.typing_to_send("a", true, TYPING_EVERY_MS));
        assert!(live.typing_to_send("a", false, 4_000));
        assert!(!live.typing_to_send("a", false, 5_000));
    }

    #[test]
    fn working_wins_over_away_and_ends_by_itself() {
        let mut live = Live::default();
        live.set_away(true);
        assert_eq!(live.state("a", 0), PresenceState::Away);
        live.set_working("a", true, 0);
        assert_eq!(live.state("a", 1), PresenceState::Working);
        assert_eq!(live.state("b", 1), PresenceState::Away);
        assert_eq!(live.state("a", WORKING_MAX_MS), PresenceState::Away);
    }

    #[test]
    fn a_step_lasts_while_working_and_a_new_task_starts_without_one() {
        let mut live = Live::default();
        live.set_step("a", "Drafting".into(), 0);
        assert_eq!((live.state("a", 1), live.step("a", 1).as_deref()), (PresenceState::Working, Some("Drafting")));
        assert_eq!(live.step("a", WORKING_MAX_MS), None, "the step ends with the work");
        live.set_step("a", "Testing".into(), 0);
        live.set_working("a", true, 5);
        assert_eq!((live.state("a", 6), live.step("a", 6)), (PresenceState::Working, None));
        live.set_step("a", "Testing".into(), 7);
        live.set_working("a", false, 8);
        assert_eq!((live.state("a", 9), live.step("a", 9)), (PresenceState::Online, None));
    }
}
