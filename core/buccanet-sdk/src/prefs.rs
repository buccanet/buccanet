//! The person's own settings, shared by every device of the person through its devices room:
//! rooms pinned in the list, archived, marked unread, locked or muted, the lists rooms belong to,
//! the lists themselves, stars and messages deleted for the person. Each setting is a key whose
//! newest change wins (its Lamport time, then the device that made it), so devices merge each
//! other's changes in any order, as contacts do. What a setting means lands in the room it names
//! (`organizing.rs`).

use std::collections::{BTreeMap, BTreeSet};

use buccanet_protocol::devices::PrefEntry;
use buccanet_protocol::wake::NotificationLevel;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::notifying::NotificationDefaults;
use crate::privacy::Audience;

/// A setting as its key names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pref {
    /// When the room was pinned to the top of the list, or none.
    RoomPinned(String),
    /// When the room was archived, or none. A later message brings it back unless archived rooms
    /// stay archived.
    RoomArchived(String),
    RoomUnread(String),
    RoomLocked(String),
    RoomLists(String),
    RoomNotifications(String),
    /// A list's name, or none once deleted.
    List(String),
    Star {
        room_id: String,
        message_id: String,
    },
    Hidden {
        room_id: String,
        message_id: String,
    },
    KeepArchived,
    /// A member's device the person checked by its safety number.
    Verified(String),
    /// How direct chats notify, unless a room has its own setting.
    NotifyDirect,
    /// How groups notify, unless a room has its own setting.
    NotifyGroups,
    /// Whether reactions to the person's messages notify.
    NotifyReactions,
    /// Who gets the person's photo (`privacy.rs`).
    PhotoAudience,
    /// Who hears the person's presence.
    PresenceAudience,
}

impl Pref {
    pub fn key(&self) -> String {
        match self {
            Pref::RoomPinned(room) => format!("room/{room}/pinned"),
            Pref::RoomArchived(room) => format!("room/{room}/archived"),
            Pref::RoomUnread(room) => format!("room/{room}/unread"),
            Pref::RoomLocked(room) => format!("room/{room}/locked"),
            Pref::RoomLists(room) => format!("room/{room}/lists"),
            Pref::RoomNotifications(room) => format!("room/{room}/notifications"),
            Pref::List(id) => format!("list/{id}"),
            Pref::Star { room_id, message_id } => format!("star/{room_id}/{message_id}"),
            Pref::Hidden { room_id, message_id } => format!("hidden/{room_id}/{message_id}"),
            Pref::KeepArchived => "setting/keepArchived".into(),
            Pref::Verified(device) => format!("verified/{device}"),
            Pref::NotifyDirect => "setting/notify/direct".into(),
            Pref::NotifyGroups => "setting/notify/groups".into(),
            Pref::NotifyReactions => "setting/notify/reactions".into(),
            Pref::PhotoAudience => "setting/audience/photo".into(),
            Pref::PresenceAudience => "setting/audience/presence".into(),
        }
    }

    pub fn parse(key: &str) -> Option<Pref> {
        let parts: Vec<&str> = key.split('/').collect();
        let owned = |part: &str| part.to_string();
        Some(match parts.as_slice() {
            ["room", room, "pinned"] => Pref::RoomPinned(owned(room)),
            ["room", room, "archived"] => Pref::RoomArchived(owned(room)),
            ["room", room, "unread"] => Pref::RoomUnread(owned(room)),
            ["room", room, "locked"] => Pref::RoomLocked(owned(room)),
            ["room", room, "lists"] => Pref::RoomLists(owned(room)),
            ["room", room, "notifications"] => Pref::RoomNotifications(owned(room)),
            ["list", id] => Pref::List(owned(id)),
            ["star", room, message] => Pref::Star { room_id: owned(room), message_id: owned(message) },
            ["hidden", room, message] => Pref::Hidden { room_id: owned(room), message_id: owned(message) },
            ["setting", "keepArchived"] => Pref::KeepArchived,
            ["verified", device] => Pref::Verified(owned(device)),
            ["setting", "notify", "direct"] => Pref::NotifyDirect,
            ["setting", "notify", "groups"] => Pref::NotifyGroups,
            ["setting", "notify", "reactions"] => Pref::NotifyReactions,
            ["setting", "audience", "photo"] => Pref::PhotoAudience,
            ["setting", "audience", "presence"] => Pref::PresenceAudience,
            _ => return None,
        })
    }

    /// The room a setting lands in, or none for a setting of the person.
    pub fn room(&self) -> Option<&str> {
        match self {
            Pref::RoomPinned(room) | Pref::RoomArchived(room) | Pref::RoomUnread(room) | Pref::RoomLocked(room) => Some(room),
            Pref::RoomLists(room) | Pref::RoomNotifications(room) => Some(room),
            Pref::Star { room_id, .. } | Pref::Hidden { room_id, .. } => Some(room_id),
            Pref::List(_) | Pref::KeepArchived | Pref::Verified(_) => None,
            Pref::NotifyDirect | Pref::NotifyGroups | Pref::NotifyReactions | Pref::PhotoAudience | Pref::PresenceAudience => None,
        }
    }

    /// True for a value this setting takes, so a device never adopts a malformed one.
    pub fn accepts(&self, value: &Value) -> bool {
        match self {
            Pref::RoomPinned(_) | Pref::RoomArchived(_) => value.is_null() || value.is_u64(),
            Pref::RoomUnread(_)
            | Pref::RoomLocked(_)
            | Pref::Star { .. }
            | Pref::Hidden { .. }
            | Pref::KeepArchived
            | Pref::Verified(_)
            | Pref::NotifyReactions => value.is_boolean(),
            Pref::NotifyDirect | Pref::NotifyGroups => serde_json::from_value::<NotificationLevel>(value.clone()).is_ok(),
            Pref::PhotoAudience | Pref::PresenceAudience => serde_json::from_value::<Audience>(value.clone()).is_ok(),
            Pref::RoomLists(_) => value.as_array().is_some_and(|ids| ids.len() <= 64 && ids.iter().all(Value::is_string)),
            // None gives the room back to its category's setting.
            Pref::RoomNotifications(_) => value.is_null() || serde_json::from_value::<NotificationLevel>(value.clone()).is_ok(),
            Pref::List(_) => value.is_null() || value.as_str().is_some_and(|name| (1..=40).contains(&name.chars().count())),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    pub lamport: u64,
    pub entries: BTreeMap<String, PrefEntry>,
    /// Keys changed here that the other devices have not heard yet.
    #[serde(default)]
    pub unsent: BTreeSet<String>,
}

impl Prefs {
    /// Records a change made on this device, and returns it to tell the other devices.
    pub fn set(&mut self, pref: &Pref, value: Value, device_id: &str) -> PrefEntry {
        self.lamport += 1;
        let entry = PrefEntry { key: pref.key(), value, lamport: self.lamport, changed_by: device_id.to_string() };
        self.entries.insert(entry.key.clone(), entry.clone());
        self.unsent.insert(entry.key.clone());
        entry
    }

    /// Takes a change from another device when it is newer than the one held. True when kept.
    pub fn merge(&mut self, entry: PrefEntry) -> bool {
        self.lamport = self.lamport.max(entry.lamport);
        if !Pref::parse(&entry.key).is_some_and(|pref| pref.accepts(&entry.value)) {
            return false;
        }
        let newer = match self.entries.get(&entry.key) {
            Some(held) => (entry.lamport, &entry.changed_by) > (held.lamport, &held.changed_by),
            None => true,
        };
        if newer {
            self.entries.insert(entry.key.clone(), entry);
        }
        newer
    }

    #[cfg(test)]
    pub fn value(&self, pref: &Pref) -> Option<&Value> {
        self.entries.get(&pref.key()).map(|entry| &entry.value)
    }

    /// The member devices the person checked.
    pub fn verified(&self) -> BTreeSet<String> {
        self.entries
            .values()
            .filter(|entry| entry.value.as_bool() == Some(true))
            .filter_map(|entry| match Pref::parse(&entry.key) {
                Some(Pref::Verified(device)) => Some(device),
                _ => None,
            })
            .collect()
    }

    /// How direct chats and groups notify unless a room has its own setting, and whether
    /// reactions notify.
    pub fn notification_defaults(&self) -> NotificationDefaults {
        let level = |pref: Pref| {
            self.entries.get(&pref.key()).and_then(|entry| serde_json::from_value(entry.value.clone()).ok()).unwrap_or_default()
        };
        let reactions = self.entries.get(&Pref::NotifyReactions.key()).and_then(|entry| entry.value.as_bool()).unwrap_or(true);
        NotificationDefaults { direct: level(Pref::NotifyDirect), groups: level(Pref::NotifyGroups), reactions }
    }

    /// Whether archived rooms stay archived when a message arrives.
    pub fn keep_archived(&self) -> bool {
        self.entries.get(&Pref::KeepArchived.key()).and_then(|entry| entry.value.as_bool()).unwrap_or(false)
    }

    /// The lists, by id, that are not deleted.
    pub fn lists(&self) -> BTreeMap<String, String> {
        self.entries
            .values()
            .filter_map(|entry| match (Pref::parse(&entry.key), entry.value.as_str()) {
                (Some(Pref::List(id)), Some(name)) => Some((id, name.to_string())),
                _ => None,
            })
            .collect()
    }

    /// The changes not heard yet by the other devices, which leave the unsent set.
    pub fn take_unsent(&mut self) -> Vec<PrefEntry> {
        let keys = std::mem::take(&mut self.unsent);
        keys.iter().filter_map(|key| self.entries.get(key).cloned()).collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn keys_read_back_and_bad_values_are_refused() {
        for pref in [Pref::RoomPinned("r".into()), Pref::Star { room_id: "r".into(), message_id: "m".into() }, Pref::KeepArchived] {
            assert_eq!(Pref::parse(&pref.key()), Some(pref));
        }
        assert!(Pref::RoomPinned("r".into()).accepts(&json!(5)) && !Pref::RoomPinned("r".into()).accepts(&json!("x")));
        assert!(!Pref::List("l".into()).accepts(&json!("")));
        assert!(Pref::RoomNotifications("r".into()).accepts(&json!("hourly")));
        assert_eq!(Pref::parse("setting/audience/photo"), Some(Pref::PhotoAudience));
        assert!(Pref::PhotoAudience.accepts(&json!("contacts")) && !Pref::PresenceAudience.accepts(&json!(true)));
    }

    #[test]
    fn the_newest_change_of_a_key_wins_in_any_order() {
        let (mut laptop, mut phone) = (Prefs::default(), Prefs::default());
        let pinned = laptop.set(&Pref::RoomPinned("r".into()), json!(10), "laptop");
        let unpinned = phone.set(&Pref::RoomPinned("r".into()), Value::Null, "phone");
        assert!(!phone.merge(pinned.clone()), "same Lamport time: the larger device name wins");
        assert!(laptop.merge(unpinned));
        assert_eq!(laptop.value(&Pref::RoomPinned("r".into())), phone.value(&Pref::RoomPinned("r".into())));
        let later = laptop.set(&Pref::RoomPinned("r".into()), Value::Null, "laptop");
        assert!(later.lamport > pinned.lamport && phone.merge(later));
        assert!(!phone.merge(PrefEntry { key: "room/r/pinned".into(), value: json!("bad"), lamport: 99, changed_by: "x".into() }));
    }
}
