//! Which messages notify the person: the one rule every app asks, so none repeats it. A message
//! notifies unless this device or another device of the person wrote it, it lands in the
//! person's devices room, its room is set to off, or the person silenced its author there. A room
//! set to a cadence notifies at most once per interval; one set to mentions notifies only for
//! messages that name the person, name everyone or answer it. Silencing a member follows the person to
//! all their devices.

use buccanet_protocol::devices::DevicesMessage;
use buccanet_protocol::kind::RoomKind;
use buccanet_protocol::wake::NotificationLevel;
use serde::{Deserialize, Serialize};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::{ChatMessage, ClientEvent};
use crate::prefs::Pref;
use crate::room_state::RoomState;
use crate::time::now_ms;

/// How rooms notify unless they have their own setting: direct chats and groups apart, and
/// reactions to the person's messages. Every device of the person shares them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationDefaults {
    pub direct: NotificationLevel,
    pub groups: NotificationLevel,
    pub reactions: bool,
}

impl NotificationDefaults {
    /// The level of a room that has no setting of its own.
    pub fn for_room(&self, room: &RoomState) -> NotificationLevel {
        if room.peer.is_some() { self.direct } else { self.groups }
    }
}

impl Inner {
    /// The seconds that must pass between two notifications of the message's room, or nothing
    /// when the message notifies nobody.
    fn notification_cadence(&self, message: &ChatMessage) -> Option<u64> {
        if message.own || message.system.is_some() {
            return None;
        }
        let room = self.state.rooms.get(&message.room_id)?;
        if matches!(room.kind, Some(RoomKind::Devices { .. })) {
            return None;
        }
        if room.notifications == NotificationLevel::Mentions && !names_person(room, message, &self.own_devices()) {
            return None;
        }
        let interval = room.notifications.interval()?;
        if let Some(author) = room.member(&message.sender_device_id) {
            let own_person = author.person_id.is_some() && author.person_id == self.own_person_id();
            if own_person || room.is_silenced(author) {
                return None;
            }
        }
        Some(if room.notifications == NotificationLevel::Every { 0 } else { u64::from(interval) })
    }
}

/// True when a message names the person, names everyone, or answers one of its messages.
fn names_person(room: &RoomState, message: &ChatMessage, own: &std::collections::BTreeSet<String>) -> bool {
    let answers_mine = message.reply_to.as_ref().is_some_and(|quote| room.messages.iter().any(|held| held.id == quote.id && held.own));
    message.mentions_all || message.mentions.iter().any(|device_id| own.contains(device_id)) || answers_mine
}

/// Adds or removes a member among the silenced of a room.
fn set_silenced(room: &mut RoomState, member: String, silenced: bool) {
    if silenced {
        room.silenced.insert(member);
    } else {
        room.silenced.remove(&member);
    }
}

impl Client {
    /// Whether a message calls for a notification now. Apps ask before each one they would show,
    /// whether a push woke them or their stream brought it.
    pub async fn notifies(&self, message: &ChatMessage) -> bool {
        let Some(cadence) = self.inner.lock().await.notification_cadence(message) else { return false };
        self.live.lock().expect("the live state lock").may_notify(&message.room_id, cadence * 1_000, now_ms())
    }

    /// How rooms without a setting of their own notify, and whether reactions do.
    pub async fn notification_defaults(&self) -> NotificationDefaults {
        self.inner.lock().await.state.prefs.notification_defaults()
    }

    /// Sets how direct chats and groups notify unless a room has its own setting, and whether
    /// reactions to the person's messages do, on each of the person's devices.
    pub async fn set_notification_defaults(&self, defaults: NotificationDefaults) -> Result<(), SdkError> {
        self.set_pref(Pref::NotifyDirect, serde_json::json!(defaults.direct)).await?;
        self.set_pref(Pref::NotifyGroups, serde_json::json!(defaults.groups)).await?;
        self.set_pref(Pref::NotifyReactions, serde_json::json!(defaults.reactions)).await?;
        self.upkeep_wakes().await
    }

    /// Gives a room back to the setting of its category, direct chats or groups.
    pub async fn reset_room_notifications(&self, room_id: &str) -> Result<(), SdkError> {
        self.inner.lock().await.room(room_id)?;
        self.set_pref(Pref::RoomNotifications(room_id.into()), serde_json::Value::Null).await?;
        self.upkeep_wakes().await
    }

    /// Silences a member of a room, or hears it again: its messages there notify nobody. The
    /// member is named by its device; the silence covers its whole person once its card is known.
    pub async fn set_member_silenced(&self, room_id: &str, device_id: &str, silenced: bool) -> Result<(), SdkError> {
        let (member, info) = {
            let mut inner = self.inner.lock().await;
            let room = inner.room_mut(room_id)?;
            let member = room
                .member(device_id)
                .map(RoomState::silence_key)
                .ok_or_else(|| SdkError::Invalid(format!("{device_id} is not a member")))?;
            set_silenced(room, member.clone(), silenced);
            let info = room.info();
            self.persist(&inner);
            (member, info)
        };
        self.host.on_event(ClientEvent::RoomUpdated { room: info });
        self.tell_devices(DevicesMessage::Silenced { room_id: room_id.into(), member, silenced }).await;
        Ok(())
    }

    /// Another device of the person silenced a member, or heard it again.
    pub(crate) async fn on_silenced(&self, room_id: &str, member: String, silenced: bool) {
        let info = {
            let mut inner = self.inner.lock().await;
            let Some(room) = inner.state.rooms.get_mut(room_id) else { return };
            set_silenced(room, member, silenced);
            let info = room.info();
            self.persist(&inner);
            info
        };
        self.host.on_event(ClientEvent::RoomUpdated { room: info });
    }
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::DeviceKind;

    use super::*;
    use crate::events::MemberInfo;
    use crate::live::Live;

    fn message(sender: &str) -> ChatMessage {
        ChatMessage {
            room_id: "r".into(),
            id: String::new(),
            seq: 1,
            sender_device_id: sender.into(),
            author_name: sender.into(),
            author_kind: DeviceKind::Human,
            text: "hello".into(),
            at: "2026-12-10T10:00:00.000Z".into(),
            own: false,
            shared: false,
            mentions: Vec::new(),
            unreadable: false,
            ..ChatMessage::default()
        }
    }

    fn member(device_id: &str, person_id: Option<&str>) -> MemberInfo {
        MemberInfo { person_id: person_id.map(str::to_string), ..MemberInfo::unverified(device_id) }
    }

    fn device_with(level: NotificationLevel, silenced: &[&str]) -> Inner {
        let mut inner = crate::commits::tests::device("ada");
        let mut room = crate::room_state::tests::room();
        room.members = vec![member("eve-phone", Some("eve")), member("bot", None)];
        room.notifications = level;
        room.silenced = silenced.iter().map(|id| id.to_string()).collect();
        inner.state.rooms.insert(room.room_id.clone(), room);
        inner
    }

    #[test]
    fn a_message_notifies_unless_own_silenced_or_in_a_room_set_to_off() {
        let every = device_with(NotificationLevel::Every, &[]);
        assert_eq!(every.notification_cadence(&message("eve-phone")), Some(0));
        assert_eq!(every.notification_cadence(&ChatMessage { own: true, ..message("eve-phone") }), None);
        assert_eq!(every.notification_cadence(&ChatMessage { room_id: "elsewhere".into(), ..message("eve-phone") }), None);
        assert_eq!(device_with(NotificationLevel::Off, &[]).notification_cadence(&message("eve-phone")), None);
        assert_eq!(device_with(NotificationLevel::TenMinutes, &[]).notification_cadence(&message("eve-phone")), Some(600));

        let silenced = device_with(NotificationLevel::Every, &["eve", "bot"]);
        assert_eq!(silenced.notification_cadence(&message("eve-phone")), None, "a person is silenced through any of its devices");
        assert_eq!(silenced.notification_cadence(&message("bot")), None, "a member with no card is silenced by its device");
    }

    #[test]
    fn a_room_set_to_a_cadence_notifies_once_per_interval() {
        let mut live = Live::default();
        assert!(live.may_notify("r", 600_000, 1_000));
        assert!(!live.may_notify("r", 600_000, 300_000));
        assert!(live.may_notify("other", 600_000, 300_000));
        assert!(live.may_notify("r", 600_000, 601_000));
        assert!(live.may_notify("r", 0, 601_001), "a room notifying every message has no cadence");
    }
}
