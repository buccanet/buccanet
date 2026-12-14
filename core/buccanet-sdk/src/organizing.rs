//! How the person organizes rooms and messages, the same on each of its devices: rooms pinned to
//! the top of the list, archived, marked unread, locked, muted or sorted into lists, stars and
//! messages deleted for the person. A change is kept in the person's settings (`prefs.rs`), lands
//! in the room it names, and goes to the other devices; a change they make lands the same way.

use buccanet_protocol::devices::{DevicesMessage, PrefEntry};
use buccanet_protocol::wake::NotificationLevel;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::prefs::Pref;
use crate::processing::Outcome;
use crate::time::now_ms;

/// What the person's settings say of one room.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomPrefs {
    #[serde(default)]
    pub pinned_at: Option<u64>,
    #[serde(default)]
    pub archived_at: Option<u64>,
    /// Archived rooms stay archived when a message arrives, a setting of the person.
    #[serde(default)]
    pub keep_archived: bool,
    #[serde(default)]
    pub marked_unread: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub lists: Vec<String>,
}

impl RoomPrefs {
    /// Archived, unless a message came after and archived rooms do not stay archived.
    pub fn archived(&self, last_activity_ms: u64) -> bool {
        self.archived_at.is_some_and(|at| self.keep_archived || last_activity_ms <= at)
    }
}

/// A list of rooms the person made, such as Work or Family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatList {
    pub id: String,
    pub name: String,
}

fn stamp(on: bool) -> Value {
    if on { json!(now_ms()) } else { Value::Null }
}

impl Inner {
    /// Lands a setting in the room or message it names, or in the person's own settings, and
    /// says what changed.
    pub(crate) fn apply_pref(&mut self, entry: &PrefEntry) -> Outcome {
        let Some(pref) = Pref::parse(&entry.key) else { return Outcome::default() };
        let Some(room_id) = pref.room().map(str::to_string) else { return self.apply_setting(&pref, &entry.value) };
        // A message deleted for the person is no jump target for the private replies that quote it.
        let hides = matches!(pref, Pref::Hidden { .. });
        let mut outcome = self.apply_room_pref(&room_id, pref, &entry.value);
        if hides {
            outcome.events.extend(self.requote_from(&room_id));
        }
        outcome
    }

    /// A setting of the person that names no room.
    fn apply_setting(&mut self, pref: &Pref, value: &Value) -> Outcome {
        match pref {
            Pref::KeepArchived => {
                let keep = value.as_bool().unwrap_or(false);
                let rooms = self.state.rooms.values_mut().map(|room| {
                    room.prefs.keep_archived = keep;
                    ClientEvent::RoomUpdated { room: room.info() }
                });
                Outcome { events: rooms.collect(), actions: Vec::new() }
            }
            Pref::List(_) => Outcome::event(ClientEvent::ListsUpdated { lists: self.lists() }),
            Pref::Verified(device) => self.mark_verified(device, value.as_bool().unwrap_or(false)),
            Pref::NotifyDirect | Pref::NotifyGroups | Pref::NotifyReactions => self.follow_notification_defaults(),
            Pref::PhotoAudience | Pref::PresenceAudience => self.apply_audience(pref, value),
            _ => Outcome::default(),
        }
    }

    /// A setting that lands in one room, or in one of its messages.
    fn apply_room_pref(&mut self, room_id: &str, pref: Pref, value: &Value) -> Outcome {
        let defaults = self.state.prefs.notification_defaults();
        let Some(room) = self.state.rooms.get_mut(room_id) else { return Outcome::default() };
        match pref {
            Pref::RoomPinned(_) => room.prefs.pinned_at = value.as_u64(),
            Pref::RoomArchived(_) => room.prefs.archived_at = value.as_u64(),
            Pref::RoomUnread(_) => room.prefs.marked_unread = value.as_bool().unwrap_or(false),
            Pref::RoomLocked(_) => room.prefs.locked = value.as_bool().unwrap_or(false),
            Pref::RoomLists(_) => room.prefs.lists = serde_json::from_value(value.clone()).unwrap_or_default(),
            Pref::RoomNotifications(_) => match serde_json::from_value(value.clone()) {
                Ok(level) => (room.notifications, room.notifications_chosen) = (level, true),
                Err(_) => (room.notifications, room.notifications_chosen) = (defaults.for_room(room), false),
            },
            Pref::Star { message_id, .. } => return mark_star(room, &message_id, value.as_bool().unwrap_or(false)),
            Pref::Hidden { message_id, .. } => toggle(&mut room.marks.hidden, &message_id, value.as_bool().unwrap_or(false)),
            _ => return Outcome::default(),
        }
        Outcome::event(ClientEvent::RoomUpdated { room: room.info() })
    }

    /// Gives the rooms without a setting of their own their category's level.
    fn follow_notification_defaults(&mut self) -> Outcome {
        let defaults = self.state.prefs.notification_defaults();
        let mut events = Vec::new();
        for room in self.state.rooms.values_mut().filter(|room| !room.notifications_chosen) {
            let level = defaults.for_room(room);
            if room.notifications != level {
                room.notifications = level;
                events.push(ClientEvent::RoomUpdated { room: room.info() });
            }
        }
        Outcome { events, actions: Vec::new() }
    }

    /// Shows a member's device as checked, or not, in every room it is in.
    fn mark_verified(&mut self, device: &str, verified: bool) -> Outcome {
        let mut events = Vec::new();
        for room in self.state.rooms.values_mut() {
            if let Some(member) = room.members.iter_mut().find(|member| member.device_id == device) {
                member.verified = verified;
                events.push(ClientEvent::RoomUpdated { room: room.info() });
            }
        }
        Outcome { events, actions: Vec::new() }
    }

    /// The person's lists, by name.
    pub(crate) fn lists(&self) -> Vec<ChatList> {
        let mut lists: Vec<ChatList> = self.state.prefs.lists().into_iter().map(|(id, name)| ChatList { id, name }).collect();
        lists.sort_by_key(|list| list.name.to_lowercase());
        lists
    }
}

fn toggle(set: &mut std::collections::BTreeSet<String>, id: &str, on: bool) {
    if on {
        set.insert(id.to_string());
    } else {
        set.remove(id);
    }
}

fn mark_star(room: &mut crate::room_state::RoomState, message_id: &str, starred: bool) -> Outcome {
    toggle(&mut room.marks.starred, message_id, starred);
    match room.messages.iter().find(|message| message.id == message_id) {
        Some(message) => Outcome::event(ClientEvent::MessageUpdated { message: room.view(message, room.reached()) }),
        None => Outcome::default(),
    }
}

impl Client {
    /// Changes one of the person's settings here, then tells its other devices.
    pub(crate) async fn set_pref(&self, pref: Pref, value: Value) -> Result<(), SdkError> {
        if !pref.accepts(&value) {
            return Err(SdkError::Invalid(format!("{} cannot take {value}", pref.key())));
        }
        let outcome = {
            let mut inner = self.inner.lock().await;
            let entry = inner.state.prefs.set(&pref, value, &self.device_id());
            let outcome = inner.apply_pref(&entry);
            self.persist(&inner);
            outcome
        };
        self.deliver(outcome).await;
        self.share_prefs().await;
        Ok(())
    }

    /// Tells the other devices the settings they have not heard yet; kept for later when the
    /// devices room cannot be reached.
    pub(crate) async fn share_prefs(&self) {
        let (room_id, entries) = {
            let mut inner = self.inner.lock().await;
            let Some(room_id) = inner.devices_room() else { return };
            (room_id, inner.state.prefs.take_unsent())
        };
        for chunk in entries.chunks(buccanet_protocol::devices::PREFS_MAX) {
            let message = DevicesMessage::Prefs { entries: chunk.to_vec() };
            if let Err(error) = self.send_devices(&room_id, message).await {
                tracing::warn!("settings: {error}");
                let mut inner = self.inner.lock().await;
                inner.state.prefs.unsent.extend(chunk.iter().map(|entry| entry.key.clone()));
                self.persist(&inner);
            }
        }
    }

    /// Every setting, for a device just linked, the audiences included even when never changed.
    pub(crate) async fn all_prefs(&self) -> Vec<PrefEntry> {
        let mut inner = self.inner.lock().await;
        inner.record_audiences();
        self.persist(&inner);
        inner.state.prefs.entries.values().cloned().collect()
    }

    /// Takes settings another device of the person changed.
    pub(crate) async fn merge_prefs(&self, entries: Vec<PrefEntry>) {
        let outcome = {
            let mut inner = self.inner.lock().await;
            let mut outcome = Outcome::default();
            for entry in entries {
                if inner.state.prefs.merge(entry.clone()) {
                    outcome.extend(inner.apply_pref(&entry));
                }
            }
            self.persist(&inner);
            outcome
        };
        self.deliver(outcome).await;
    }

    /// Pins a room to the top of the list, or unpins it.
    pub async fn set_room_pinned(&self, room_id: &str, pinned: bool) -> Result<(), SdkError> {
        self.set_pref(Pref::RoomPinned(room_id.into()), stamp(pinned)).await
    }

    /// Archives a room out of the main list, or brings it back.
    pub async fn set_archived(&self, room_id: &str, archived: bool) -> Result<(), SdkError> {
        self.set_pref(Pref::RoomArchived(room_id.into()), stamp(archived)).await
    }

    /// Whether archived rooms stay archived when a message arrives.
    pub async fn set_keep_archived(&self, keep: bool) -> Result<(), SdkError> {
        self.set_pref(Pref::KeepArchived, json!(keep)).await
    }

    /// Marks a room unread as a reminder, or takes the mark off. Reading the room takes it off.
    pub async fn set_marked_unread(&self, room_id: &str, unread: bool) -> Result<(), SdkError> {
        self.set_pref(Pref::RoomUnread(room_id.into()), json!(unread)).await
    }

    /// Locks a room behind the device's own unlock, or opens it; apps hide its previews.
    pub async fn set_room_locked(&self, room_id: &str, locked: bool) -> Result<(), SdkError> {
        self.set_pref(Pref::RoomLocked(room_id.into()), json!(locked)).await
    }

    /// The lists a room belongs to.
    pub async fn set_room_lists(&self, room_id: &str, lists: Vec<String>) -> Result<(), SdkError> {
        self.set_pref(Pref::RoomLists(room_id.into()), json!(lists)).await
    }

    /// Makes a list and returns it.
    pub async fn create_list(&self, name: &str) -> Result<ChatList, SdkError> {
        let id = crate::outbox::new_message_id();
        self.set_pref(Pref::List(id.clone()), json!(name.trim())).await?;
        Ok(ChatList { id, name: name.trim().to_string() })
    }

    pub async fn rename_list(&self, id: &str, name: &str) -> Result<(), SdkError> {
        self.set_pref(Pref::List(id.into()), json!(name.trim())).await
    }

    /// Deletes a list; its rooms stay, out of it.
    pub async fn delete_list(&self, id: &str) -> Result<(), SdkError> {
        self.set_pref(Pref::List(id.into()), Value::Null).await
    }

    /// Whether archived rooms stay archived when a message arrives.
    pub async fn keep_archived(&self) -> bool {
        self.inner.lock().await.state.prefs.keep_archived()
    }

    pub async fn lists(&self) -> Vec<ChatList> {
        self.inner.lock().await.lists()
    }

    /// Sets how often a room notifies the person, on each of its devices.
    pub async fn set_room_notifications(&self, room_id: &str, level: NotificationLevel) -> Result<(), SdkError> {
        self.inner.lock().await.room(room_id)?;
        self.set_pref(Pref::RoomNotifications(room_id.into()), json!(level)).await?;
        self.upkeep_wakes().await
    }
}
