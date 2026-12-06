//! What a room service keeps beside its profile: the room it serves, when it created it, and
//! when each member joined, last wrote and how many messages it wrote, in a JSON file of the
//! profile folder (`public.json` for the door, `guide.json` for the guide). The operator's
//! blocklist is the `blocklist` file of the profile folder, one device id per line.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::profile::write_private;

const BLOCKLIST_FILE: &str = "blocklist";
/// Above this share of its seats, in percent, the room is crowded.
const CROWDED_PERCENT: u64 = 90;
/// The longest a member may stay quiet in a crowded room.
pub const CROWDED_IDLE: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Presence {
    pub joined_ms: i64,
    pub active_ms: i64,
    /// The messages the member wrote while the service watched.
    #[serde(default)]
    pub writes: u32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ledger {
    pub room_id: Option<String>,
    pub created_ms: i64,
    pub members: BTreeMap<String, Presence>,
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl Ledger {
    pub fn load(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_private(path, &serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?)
    }

    /// A new room to serve, with nobody known in it yet.
    pub fn start_room(&mut self, room_id: &str, now: i64) {
        *self = Self { room_id: Some(room_id.to_string()), created_ms: now, members: BTreeMap::new() };
    }

    /// Keeps a presence for each member of the room, new ones counted from `now`, and forgets
    /// the others.
    pub fn adopt(&mut self, member_ids: &[String], now: i64) {
        self.members.retain(|device_id, _| member_ids.contains(device_id));
        for device_id in member_ids {
            self.members.entry(device_id.clone()).or_insert(Presence { joined_ms: now, active_ms: now, writes: 0 });
        }
    }

    /// Records a message of a member, counted from `now` when the member is new to the ledger,
    /// and returns how many messages it wrote.
    pub fn wrote(&mut self, device_id: &str, now: i64) -> u32 {
        let presence = self.members.entry(device_id.to_string()).or_insert(Presence { joined_ms: now, active_ms: now, writes: 0 });
        presence.active_ms = now;
        presence.writes += 1;
        presence.writes
    }

    /// Members who joined more than `idle` ago and wrote nothing for as long, `keep` excepted.
    pub fn idle(&self, now: i64, idle: Duration, keep: &[String]) -> Vec<String> {
        let limit = now - idle.as_millis() as i64;
        self.members
            .iter()
            .filter(|(device_id, presence)| !keep.contains(device_id) && presence.joined_ms < limit && presence.active_ms < limit)
            .map(|(device_id, _)| device_id.clone())
            .collect()
    }

    /// The moment the first member, `keep` excepted, turns idle after `idle` of silence.
    pub fn next_idle_ms(&self, idle: Duration, keep: &[String]) -> Option<i64> {
        let idle = idle.as_millis() as i64;
        let quiet_since = self.members.iter().filter(|(device_id, _)| !keep.contains(device_id));
        quiet_since.map(|(_, presence)| presence.joined_ms.max(presence.active_ms) + idle + 1).min()
    }
}

/// How long a member may stay quiet: `idle`, or [`CROWDED_IDLE`] at most once the room holds
/// more than 90 percent of its seats, so quiet joins cannot keep it full for a day.
pub fn idle_limit(members: usize, max_members: u32, idle: Duration) -> Duration {
    let crowded = members as u64 * 100 > u64::from(max_members) * CROWDED_PERCENT;
    if crowded { idle.min(CROWDED_IDLE) } else { idle }
}

/// The device ids the operator blocked, comments and blank lines skipped.
pub fn blocklist(dir: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(dir.join(BLOCKLIST_FILE)) else { return Vec::new() };
    text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_quiet_since_they_joined_long_ago_are_idle() {
        let mut ledger = Ledger::default();
        ledger.start_room("r", 0);
        ledger.adopt(&["door".into(), "quiet".into(), "talker".into()], 0);
        assert_eq!(ledger.wrote("talker", 50_000), 1);
        ledger.adopt(&["door".into(), "quiet".into(), "talker".into(), "late".into()], 55_000);
        assert_eq!(ledger.next_idle_ms(Duration::from_secs(30), &["door".into()]), Some(30_001));
        let idle = ledger.idle(70_000, Duration::from_secs(30), &["door".into()]);
        assert_eq!(idle, vec!["quiet".to_string()]);
        ledger.adopt(&["door".into(), "talker".into()], 70_000);
        assert!(!ledger.members.contains_key("quiet"));
        assert_eq!(ledger.next_idle_ms(Duration::from_secs(30), &["door".into()]), Some(80_001));
    }

    #[test]
    fn a_crowded_room_keeps_quiet_members_one_hour() {
        let day = Duration::from_secs(86_400);
        assert_eq!(idle_limit(180, 200, day), day);
        assert_eq!(idle_limit(181, 200, day), CROWDED_IDLE);
        assert_eq!(idle_limit(181, 200, Duration::from_secs(60)), Duration::from_secs(60));
    }
}
