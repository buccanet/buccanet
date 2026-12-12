//! What the members of a room are doing, learned from their signals: online, away or working,
//! the step an agent at work names, typing, and how far they read. Held in memory only, never saved: it describes the moment.

use std::collections::HashMap;

use buccanet_protocol::signal::{PresenceState, SignalBody, step_text};
use serde::{Deserialize, Serialize};

/// A member heard from within this window is online. Heartbeats come every 45 to 75 seconds,
/// and a browser tab in the background delays its timers to about once a minute.
pub const PRESENCE_TTL_MS: u64 = 190_000;
/// A member typing is shown as typing for this long after its last typing signal.
pub const TYPING_TTL_MS: u64 = 6_000;
/// Signals older than this are refused: they come from a replay, not from the member.
pub const SIGNAL_MAX_AGE_MS: u64 = 300_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Presence {
    Online,
    Away,
    Working,
    Offline,
}

/// One member's activity in one room, as apps show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub device_id: String,
    pub presence: Presence,
    pub typing: bool,
    /// Recording a voice message, which shows apart from typing; `typing` is true with it.
    #[serde(default)]
    pub recording: bool,
    /// The last seq of the room the member read, when it shares it.
    pub read_seq: Option<u64>,
    /// What an agent at work does now, such as `Drafting release notes`, while it shows working.
    #[serde(default)]
    pub step: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct Heard {
    presence: Option<PresenceState>,
    presence_at: u64,
    typing_until: u64,
    recording: bool,
    read_seq: Option<u64>,
    step: Option<String>,
}

impl Heard {
    fn view(&self, device_id: &str, now: u64) -> Activity {
        let presence = match self.presence {
            Some(state) if now.saturating_sub(self.presence_at) < PRESENCE_TTL_MS => match state {
                PresenceState::Online => Presence::Online,
                PresenceState::Away => Presence::Away,
                PresenceState::Working => Presence::Working,
            },
            _ => Presence::Offline,
        };
        let step = if presence == Presence::Working { self.step.clone() } else { None };
        let typing = now < self.typing_until;
        Activity { device_id: device_id.to_string(), presence, typing, recording: typing && self.recording, read_seq: self.read_seq, step }
    }

    /// The next moment this member's activity changes by itself.
    fn next_change(&self, now: u64) -> Option<u64> {
        let presence_ends = self.presence.map(|_| self.presence_at + PRESENCE_TTL_MS).filter(|at| *at > now);
        let typing_ends = Some(self.typing_until).filter(|at| *at > now);
        presence_ends.into_iter().chain(typing_ends).min()
    }
}

/// What a received signal changed.
#[derive(Debug, PartialEq, Eq)]
pub struct Heeded {
    pub activity: Activity,
    /// The member came back after being offline, so it has not heard this device's presence.
    pub returned: bool,
}

/// The activity of every room, keyed by room id then device id.
#[derive(Debug, Default)]
pub struct Activities {
    rooms: HashMap<String, HashMap<String, Heard>>,
    /// What each room showed last, so a change is announced once.
    shown: HashMap<(String, String), Activity>,
}

impl Activities {
    /// Takes a checked signal. Returns the member's activity when it changed.
    pub fn heed(&mut self, room_id: &str, device_id: &str, body: SignalBody, now: u64) -> Option<Heeded> {
        let heard = self.rooms.entry(room_id.to_string()).or_default().entry(device_id.to_string()).or_default();
        let was_offline = heard.view(device_id, now).presence == Presence::Offline;
        let mut returned = false;
        match body {
            SignalBody::Typing { active } => (heard.typing_until, heard.recording) = (if active { now + TYPING_TTL_MS } else { 0 }, false),
            SignalBody::Recording { active } => {
                (heard.typing_until, heard.recording) = (if active { now + TYPING_TTL_MS } else { 0 }, active)
            }
            SignalBody::Read { seq } => heard.read_seq = Some(heard.read_seq.map_or(seq, |known| known.max(seq))),
            SignalBody::Presence { state, read_seq } => {
                heard.presence = Some(state);
                heard.presence_at = now;
                if let Some(seq) = read_seq {
                    heard.read_seq = Some(heard.read_seq.map_or(seq, |known| known.max(seq)));
                }
                if state != PresenceState::Working {
                    heard.step = None;
                }
                returned = was_offline;
            }
            // A step that is not one line of `STEP_MAX_CHARS` at most is dropped, as a sender refuses it.
            SignalBody::Step { text } => heard.step = text.filter(|text| step_text(text).as_ref() == Some(text)),
            // A received position moves the sender's ticks, kept with the room, not its activity.
            SignalBody::Received { .. } | SignalBody::Unknown => return None,
        }
        let activity = heard.view(device_id, now);
        self.announce(room_id, activity).map(|activity| Heeded { activity, returned })
    }

    /// Records `activity` as shown; returns it when it differs from what was shown before.
    fn announce(&mut self, room_id: &str, activity: Activity) -> Option<Activity> {
        let key = (room_id.to_string(), activity.device_id.clone());
        if self.shown.get(&key) == Some(&activity) {
            return None;
        }
        self.shown.insert(key, activity.clone());
        Some(activity)
    }

    /// The activities that changed by themselves by `now`: presence that expired, typing that stopped.
    pub fn expire(&mut self, now: u64) -> Vec<(String, Activity)> {
        let views: Vec<(String, Activity)> = self
            .rooms
            .iter()
            .flat_map(|(room_id, members)| members.iter().map(move |(device_id, heard)| (room_id.clone(), heard.view(device_id, now))))
            .collect();
        views.into_iter().filter_map(|(room_id, activity)| self.announce(&room_id, activity).map(|activity| (room_id, activity))).collect()
    }

    /// The next moment an activity changes by itself.
    pub fn next_change(&self, now: u64) -> Option<u64> {
        self.rooms.values().flat_map(|members| members.values().filter_map(|heard| heard.next_change(now))).min()
    }

    pub fn room(&self, room_id: &str, now: u64) -> Vec<Activity> {
        let Some(members) = self.rooms.get(room_id) else { return Vec::new() };
        let mut activities: Vec<Activity> = members.iter().map(|(device_id, heard)| heard.view(device_id, now)).collect();
        activities.sort_by(|a, b| a.device_id.cmp(&b.device_id));
        activities
    }

    /// Keeps the activity of a room's current members only; a room this device left keeps none.
    pub fn keep_members(&mut self, room_id: &str, members: &[&str]) {
        if let Some(heard) = self.rooms.get_mut(room_id) {
            heard.retain(|device_id, _| members.contains(&device_id.as_str()));
        }
        self.shown.retain(|(room, device_id), _| room != room_id || members.contains(&device_id.as_str()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presence(state: PresenceState, read_seq: Option<u64>) -> SignalBody {
        SignalBody::Presence { state, read_seq }
    }

    #[test]
    fn presence_lasts_its_window_and_a_return_is_noticed() {
        let mut activities = Activities::default();
        let heeded = activities.heed("room", "bob", presence(PresenceState::Online, Some(4)), 1_000).unwrap();
        assert_eq!(heeded.activity.presence, Presence::Online);
        assert_eq!(heeded.activity.read_seq, Some(4));
        assert!(heeded.returned);
        assert_eq!(activities.heed("room", "bob", presence(PresenceState::Online, Some(4)), 60_000), None);
        assert_eq!(activities.next_change(60_000), Some(60_000 + PRESENCE_TTL_MS));
        let expired = activities.expire(60_000 + PRESENCE_TTL_MS);
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].1.presence, Presence::Offline);
        let back = activities.heed("room", "bob", presence(PresenceState::Working, None), 400_000).unwrap();
        assert!(back.returned);
        assert_eq!(back.activity.presence, Presence::Working);
        assert_eq!(back.activity.read_seq, Some(4), "a heartbeat without a position keeps the one known");
    }

    #[test]
    fn typing_stops_by_itself_and_read_positions_only_move_forward() {
        let mut activities = Activities::default();
        assert!(activities.heed("room", "bob", SignalBody::Typing { active: true }, 0).unwrap().activity.typing);
        let recording = activities.heed("room", "bob", SignalBody::Recording { active: true }, 0).unwrap().activity;
        assert!(recording.typing && recording.recording, "recording shows apart from typing");
        assert_eq!(activities.next_change(0), Some(TYPING_TTL_MS));
        assert!(!activities.expire(TYPING_TTL_MS)[0].1.typing);
        activities.heed("room", "bob", SignalBody::Read { seq: 9 }, 7_000);
        activities.heed("room", "bob", SignalBody::Read { seq: 5 }, 8_000);
        assert_eq!(activities.room("room", 8_000)[0].read_seq, Some(9));
    }

    #[test]
    fn a_step_shows_while_its_agent_works_and_clears_once_it_stops() {
        let mut activities = Activities::default();
        let step = |text: &str| SignalBody::Step { text: Some(text.into()) };
        activities.heed("room", "bot", presence(PresenceState::Working, None), 0);
        let shown = activities.heed("room", "bot", step("Drafting release notes"), 10).unwrap().activity;
        assert_eq!((shown.presence, shown.step.as_deref()), (Presence::Working, Some("Drafting release notes")));
        assert_eq!(activities.heed("room", "bot", presence(PresenceState::Working, None), 20), None, "a heartbeat keeps the step");
        let cleared = activities.heed("room", "bot", SignalBody::Step { text: None }, 30).unwrap().activity;
        assert_eq!(cleared.step, None);
        activities.heed("room", "bot", step("Testing"), 40);
        let done = activities.heed("room", "bot", presence(PresenceState::Online, None), 50).unwrap().activity;
        assert_eq!((done.presence, done.step), (Presence::Online, None));
        activities.heed("room", "bot", presence(PresenceState::Working, None), 60);
        assert_eq!(activities.room("room", 60)[0].step, None, "an answered step does not come back");
        assert_eq!(activities.heed("room", "bot", step(&"a".repeat(81)), 70), None, "a step too long is dropped");
    }

    #[test]
    fn a_step_heard_before_working_waits_for_it_and_offline_hides_it() {
        let mut activities = Activities::default();
        activities.heed("room", "bot", presence(PresenceState::Online, None), 0);
        activities.heed("room", "bot", SignalBody::Step { text: Some("Reading".into()) }, 1);
        assert_eq!(activities.room("room", 1)[0].step, None);
        activities.heed("room", "bot", presence(PresenceState::Working, None), 2);
        assert_eq!(activities.room("room", 2)[0].step.as_deref(), Some("Reading"));
        assert_eq!(activities.room("room", 2 + PRESENCE_TTL_MS)[0].step, None);
    }

    #[test]
    fn a_member_that_left_is_forgotten() {
        let mut activities = Activities::default();
        activities.heed("room", "bob", presence(PresenceState::Online, None), 0);
        activities.keep_members("room", &["ada"]);
        assert!(activities.room("room", 0).is_empty());
    }
}
