//! What happened to a room, shown among its messages: members who joined or left, admins added
//! or removed, the title, description, photo and settings changed. Each is a message of its own
//! with `system` set, at the place in the log where it happened, so every member sees the same
//! history; it never counts as unread and never notifies.

use serde::{Deserialize, Serialize};

use crate::events::{ChatMessage, MemberInfo};
use crate::room_state::RoomState;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SystemEvent {
    #[serde(rename_all = "camelCase")]
    MemberJoined {
        device_id: String,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    MemberLeft {
        device_id: String,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    AdminAdded {
        device_id: String,
        name: String,
    },
    #[serde(rename_all = "camelCase")]
    AdminRemoved {
        device_id: String,
        name: String,
    },
    TitleChanged {
        title: String,
    },
    DescriptionChanged,
    PhotoChanged,
    /// Only admins write now, or everyone again.
    AdminsOnly {
        on: bool,
    },
    /// New messages disappear after `secs`, or stay when 0.
    Disappearing {
        secs: u32,
    },
    /// New members receive the latest messages, or not.
    HistorySharing {
        on: bool,
    },
    /// New members wait for an admin's approval, or join without it.
    Approval {
        on: bool,
    },
    /// The room holds up to `max` members.
    MemberLimit {
        max: u32,
    },
    /// Agents send `burst` texts in a row before a person writes; `NO_AGENT_BURST` for any number.
    AgentBurst {
        burst: u32,
    },
}

impl RoomState {
    /// Adds what happened at `seq` among the room's messages, and returns the message to show.
    pub fn note(&mut self, seq: u64, event: SystemEvent) -> ChatMessage {
        let count = self.messages.iter().filter(|message| message.seq == seq && message.system.is_some()).count();
        let message = ChatMessage {
            room_id: self.room_id.clone(),
            id: format!("sys-{seq}-{count}"),
            seq,
            at: crate::time::now_iso(),
            system: Some(event),
            ..ChatMessage::default()
        };
        self.store_message(message.clone());
        message
    }
}

impl RoomState {
    /// The notes about these members, as they show now, for apps to show again once a member's
    /// name arrived.
    pub fn notes_about(&self, device_ids: &[String]) -> Vec<ChatMessage> {
        let about = |event: &SystemEvent| match event {
            SystemEvent::MemberJoined { device_id, .. }
            | SystemEvent::AdminAdded { device_id, .. }
            | SystemEvent::AdminRemoved { device_id, .. } => device_ids.contains(device_id),
            _ => false,
        };
        let reached = self.reached();
        self.messages
            .iter()
            .filter(|message| message.system.as_ref().is_some_and(about))
            .map(|message| self.view(message, reached))
            .collect()
    }
}

/// What changed between the member lists before and after a commit: who joined, who left, and
/// whose admin role changed. Nothing when the list before was empty, as when this device joined.
pub fn member_changes(before: &[MemberInfo], after: &[MemberInfo]) -> Vec<SystemEvent> {
    if before.is_empty() {
        return Vec::new();
    }
    let find = |list: &[MemberInfo], id: &str| list.iter().find(|member| member.device_id == id).cloned();
    let mut events = Vec::new();
    for member in after {
        let (device_id, name) = (member.device_id.clone(), member.name.clone());
        match find(before, &member.device_id) {
            None => events.push(SystemEvent::MemberJoined { device_id, name }),
            Some(held) if held.admin != member.admin && member.admin => events.push(SystemEvent::AdminAdded { device_id, name }),
            Some(held) if held.admin != member.admin => events.push(SystemEvent::AdminRemoved { device_id, name }),
            Some(_) => {}
        }
    }
    for member in before.iter().filter(|member| find(after, &member.device_id).is_none()) {
        events.push(SystemEvent::MemberLeft { device_id: member.device_id.clone(), name: member.name.clone() });
    }
    events
}

/// The line a direct chat shows when the other person's last device leaves it. Only that is
/// news there: devices of either person come and go by themselves.
pub fn peer_left(before: &[MemberInfo], after: &[MemberInfo], peer: &str) -> Option<SystemEvent> {
    let of_peer = |member: &&MemberInfo| member.person_id.as_deref() == Some(peer);
    let last = before.iter().rfind(of_peer)?;
    (!after.iter().any(|member| of_peer(&member)))
        .then(|| SystemEvent::MemberLeft { device_id: last.device_id.clone(), name: last.name.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(id: &str, admin: bool) -> MemberInfo {
        MemberInfo { admin, ..MemberInfo::unverified(id) }
    }

    #[test]
    fn joins_departures_and_admin_changes_are_told_and_a_first_list_is_not() {
        assert!(member_changes(&[], &[member("ada", true)]).is_empty());
        let events =
            member_changes(&[member("ada", true), member("bob", false)], &[member("ada", true), member("bob", true), member("eve", false)]);
        assert!(matches!(&events[0], SystemEvent::AdminAdded { device_id, .. } if device_id == "bob"));
        assert!(matches!(&events[1], SystemEvent::MemberJoined { device_id, .. } if device_id == "eve"));
        let left = member_changes(&[member("ada", true), member("bob", false)], &[member("ada", true)]);
        assert!(matches!(&left[0], SystemEvent::MemberLeft { device_id, .. } if device_id == "bob"));
    }
}
