//! What the members of the open room do, as the terminal UI shows it, and what the person here
//! does: typing while the input holds a message, away after a while without a key, and read up to
//! the newest message while the conversation is followed at its bottom.

use std::time::{Duration, Instant};

use buccanet_sdk::{Activity, Presence};

use super::app::App;

/// The person shows away after this long without a key.
const AWAY_AFTER: Duration = Duration::from_secs(300);

impl App {
    pub fn on_activity(&mut self, room_id: String, activity: Activity) {
        self.activity.entry(room_id).or_default().insert(activity.device_id.clone(), activity);
    }

    /// What a member of the open room does, when this device heard from it.
    pub fn activity_of(&self, device_id: &str) -> Option<&Activity> {
        self.activity.get(&self.room_id()?)?.get(device_id)
    }

    pub fn presence_of(&self, device_id: &str) -> Presence {
        self.activity_of(device_id).map_or(Presence::Offline, |activity| activity.presence)
    }

    /// What an agent of the open room at work says it does now.
    pub fn step_of(&self, device_id: &str) -> Option<&str> {
        self.activity_of(device_id)?.step.as_deref()
    }

    /// The names of the open room's members who type now.
    pub fn typing_names(&self) -> Vec<String> {
        let Some(room) = self.room() else { return Vec::new() };
        let typing = |device_id: &str| self.activity_of(device_id).is_some_and(|activity| activity.typing);
        room.members.iter().filter(|member| typing(&member.device_id)).map(|member| member.name.clone()).collect()
    }

    /// The names of the open room's other members who read up to `seq`.
    pub fn readers_of(&self, seq: u64) -> Vec<String> {
        let Some(room) = self.room() else { return Vec::new() };
        let read = |device_id: &str| self.activity_of(device_id).and_then(|activity| activity.read_seq).is_some_and(|read| read >= seq);
        room.members.iter().filter(|member| read(&member.device_id)).map(|member| member.name.clone()).collect()
    }

    /// Marks the open room read up to its newest message, while the person follows it.
    pub async fn mark_read_here(&mut self) {
        let (Some(room), Some(newest)) = (self.room_id(), self.messages.last().map(|message| message.seq)) else { return };
        if self.scroll_back > 0 || self.room().is_some_and(|room| room.read_seq >= newest) {
            return;
        }
        if let Ok(info) = self.client.mark_read(&room, newest).await
            && let Some(slot) = self.rooms.get_mut(self.selected)
        {
            *slot = info;
        }
    }

    /// Tells the open room whether a message is being typed; commands do not count.
    pub async fn input_changed(&mut self) {
        let Some(room) = self.room_id() else { return };
        let draft = self.input.text();
        let typing = !draft.trim().is_empty() && !draft.starts_with('/');
        let _ = self.client.set_typing(&room, typing).await;
    }

    /// A key from the person: back from away.
    pub fn key_pressed(&mut self) {
        self.last_input = Instant::now();
        if self.away {
            self.away = false;
            self.client.set_away(false);
        }
    }

    /// When the person shows away unless a key comes first.
    pub fn away_at(&self) -> Option<Instant> {
        (!self.away).then_some(self.last_input + AWAY_AFTER)
    }

    pub fn went_idle(&mut self) {
        if !self.away && self.last_input.elapsed() >= AWAY_AFTER {
            self.away = true;
            self.client.set_away(true);
        }
    }
}
