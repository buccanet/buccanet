//! The room a service keeps: its client, the ledger of its members, and the sweep that removes
//! the members on the blocklist and those who stay quiet too long.

use std::path::PathBuf;
use std::time::Duration;

use buccanet_sdk::{Client, RoomInfo};

use super::ledger::{Ledger, blocklist, idle_limit, now_ms};
use super::{Backoff, RETRY};
use crate::host::{Events, open_client};
use crate::mcp::control;
use crate::profile::Profile;

/// How a service keeps its room: the ledger file and when a member counts as idle.
pub struct Keeping {
    pub ledger_file: &'static str,
    pub max_members: u32,
    pub idle: Duration,
}

pub struct Keeper {
    pub client: Client,
    pub dir: PathBuf,
    pub ledger: Ledger,
    pub backoff: Backoff,
    /// The room served, empty until it opens.
    pub room_id: String,
    keeping: Keeping,
    /// After a removal failed, the sweep waits until then.
    sweep_after_ms: Option<i64>,
}

impl Keeper {
    /// Opens the profile's client, catches up with the relay and answers the commands that
    /// reach the profile while the service owns it, such as `bucca invite` or `bucca remove`.
    pub async fn open(profile: &Profile, keeping: Keeping) -> Result<(Self, Events), Box<dyn std::error::Error>> {
        let (client, events) = open_client(profile).await?;
        client.sync().await?;
        control::serve_profile(profile, &client)?;
        let ledger = Ledger::load(&profile.dir.join(keeping.ledger_file))?;
        let keeper = Self {
            client,
            dir: profile.dir.clone(),
            ledger,
            backoff: Backoff::default(),
            room_id: String::new(),
            keeping,
            sweep_after_ms: None,
        };
        Ok((keeper, events))
    }

    /// Follows the relay's stream, whose events reach the service's channel.
    pub fn follow(&self) {
        let client = self.client.clone();
        tokio::spawn(async move { client.run().await });
    }

    pub fn save(&self) {
        if let Err(error) = self.ledger.save(&self.dir.join(self.keeping.ledger_file)) {
            eprintln!("the ledger was not saved: {error}");
        }
    }

    /// The room of the ledger, while this device administers it.
    pub async fn ledger_room(&self) -> Option<RoomInfo> {
        let room_id = self.ledger.room_id.as_deref()?;
        self.client.room(room_id).await.ok().filter(|room| room.admin)
    }

    /// Records a room the relay just created, before anything else happens to it, so a failure
    /// afterwards leaves a room the next attempt serves instead of one more room.
    pub fn start_room(&mut self, room_id: &str) {
        self.ledger.start_room(room_id, now_ms());
        self.save();
        println!("created room {room_id}");
    }

    pub fn adopt(&mut self, room: &RoomInfo) {
        let member_ids: Vec<String> = room.members.iter().map(|member| member.device_id.clone()).collect();
        self.ledger.adopt(&member_ids, now_ms());
        self.save();
    }

    /// Records a message of a member and returns how many messages it wrote.
    pub fn wrote(&mut self, device_id: &str) -> u32 {
        let writes = self.ledger.wrote(device_id, now_ms());
        self.save();
        writes
    }

    fn idle_limit(&self) -> Duration {
        idle_limit(self.ledger.members.len(), self.keeping.max_members, self.keeping.idle)
    }

    /// The next moment a member turns idle, not before a failed removal may be tried again.
    pub fn next_sweep_ms(&self) -> Option<i64> {
        let idle = self.ledger.next_idle_ms(self.idle_limit(), &[self.client.device_id()])?;
        Some(self.sweep_after_ms.map_or(idle, |after| idle.max(after)))
    }

    /// Removes the members on the blocklist and those idle too long, and forgets each one
    /// removed. After a failure the next sweep waits 10 seconds.
    pub async fn sweep(&mut self) {
        let now = now_ms();
        if self.sweep_after_ms.is_some_and(|after| now < after) {
            return;
        }
        let me = self.client.device_id();
        let blocked = blocklist(&self.dir);
        let idle = self.ledger.idle(now, self.idle_limit(), std::slice::from_ref(&me));
        let blocked_members = self.ledger.members.keys().filter(|id| blocked.contains(id) && **id != me).cloned();
        let removals: Vec<(String, &str)> = blocked_members
            .map(|id| (id, "blocklisted"))
            .chain(idle.into_iter().filter(|id| !blocked.contains(id)).map(|id| (id, "idle")))
            .collect();
        if removals.is_empty() {
            return;
        }
        let removed = super::remove_members(&self.client, &self.room_id, &removals).await;
        self.ledger.members.retain(|device_id, _| !removed.contains(device_id));
        self.save();
        let failed = removed.len() < removals.len();
        self.sweep_after_ms = failed.then(|| now_ms() + RETRY.as_millis() as i64);
    }
}
