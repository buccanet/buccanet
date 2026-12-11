//! How far the other members of a room received and read, and what that makes of each message of
//! this person: sent, delivered once every other member received it, read once every other member
//! read it. Positions come from `received` and `read` signals and are kept with the room, so the
//! ticks a person saw survive a restart. The person's own other devices do not count.

use serde::{Deserialize, Serialize};

use crate::events::{ChatMessage, Delivery};
use crate::room_state::RoomState;

/// How far one member received and read the room's log.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub received: u64,
    pub read: u64,
}

impl Position {
    /// Moves forward only: a late signal never takes a tick back.
    fn advance(&mut self, received: u64, read: u64) -> bool {
        let before = *self;
        self.read = self.read.max(read);
        self.received = self.received.max(received).max(self.read);
        before != *self
    }
}

/// When this device learned that a member reached a position, kept for the last advances so
/// message info can say when a message was delivered to each member and read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionStep {
    pub received: u64,
    pub read: u64,
    pub at_ms: u64,
}

/// Advances kept per member: enough for the messages a person checks the info of.
const STEPS_KEPT: usize = 200;

/// The positions every other member reached: what they all received, and what they all read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reached {
    pub delivered_seq: u64,
    pub read_seq: u64,
}

impl RoomState {
    /// Takes a member's position. True when what every member reached may have moved.
    pub fn heed_position(&mut self, device_id: &str, received: u64, read: u64, at_ms: u64) -> bool {
        if self.member(device_id).is_none() {
            return false;
        }
        let position = self.positions.entry(device_id.to_string()).or_default();
        if !position.advance(received, read) {
            return false;
        }
        let step = PositionStep { received: position.received, read: position.read, at_ms };
        let steps = self.position_steps.entry(device_id.to_string()).or_default();
        steps.push(step);
        if steps.len() > STEPS_KEPT {
            steps.remove(0);
        }
        true
    }

    /// When this device learned that a member received, and read, the message at `seq`; none
    /// when it reached it before the advances kept.
    pub fn reached_at(&self, device_id: &str, seq: u64) -> (Option<u64>, Option<u64>) {
        let steps = self.position_steps.get(device_id).map(Vec::as_slice).unwrap_or_default();
        let first = |reached: fn(&PositionStep) -> u64| steps.iter().find(|step| reached(step) >= seq).map(|step| step.at_ms);
        (first(|step| step.received), first(|step| step.read))
    }

    /// What every member outside this person reached; none in a room where nobody else is.
    pub fn reached(&self) -> Option<Reached> {
        let others: Vec<Position> = self
            .members
            .iter()
            .filter(|member| !member.own)
            .map(|member| self.positions.get(&member.device_id).copied().unwrap_or_default())
            .collect();
        if others.is_empty() {
            return None;
        }
        Some(Reached {
            delivered_seq: others.iter().map(|position| position.received).min().unwrap_or(0),
            read_seq: others.iter().map(|position| position.read).min().unwrap_or(0),
        })
    }

    /// A stored message with how far it got, when it is the person's own.
    pub fn with_delivery(&self, message: &ChatMessage, reached: Option<Reached>) -> ChatMessage {
        if !message.own {
            return message.clone();
        }
        let delivery = match reached {
            Some(reached) if message.seq <= reached.read_seq => Delivery::Read,
            Some(reached) if message.seq <= reached.delivered_seq => Delivery::Delivered,
            _ => Delivery::Sent,
        };
        ChatMessage { delivery: Some(delivery), ..message.clone() }
    }
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::DeviceKind;

    use super::*;
    use crate::events::MemberInfo;
    use crate::room_state::tests::room;

    fn member(device_id: &str, own: bool) -> MemberInfo {
        MemberInfo { own, ..MemberInfo::unverified(device_id) }
    }

    fn own_message(seq: u64) -> ChatMessage {
        ChatMessage {
            room_id: "r".into(),
            id: format!("seq-{seq}"),
            seq,
            sender_device_id: "me".into(),
            author_name: "Ada".into(),
            author_kind: DeviceKind::Human,
            text: "hi".into(),
            at: "2026-11-23T00:00:00Z".into(),
            own: true,
            shared: false,
            mentions: vec![],
            unreadable: false,
            ..ChatMessage::default()
        }
    }

    #[test]
    fn a_message_is_delivered_and_read_once_every_other_member_is() {
        let mut room = room();
        room.members = vec![member("me", true), member("my-phone", true), member("bob", false), member("eve", false)];
        let delivery = |room: &RoomState| room.with_delivery(&own_message(5), room.reached()).delivery;
        assert_eq!(delivery(&room), Some(Delivery::Sent));
        assert!(room.heed_position("bob", 5, 5, 1_000));
        assert_eq!(delivery(&room), Some(Delivery::Sent), "Eve has not received it");
        assert!(room.heed_position("eve", 6, 0, 2_000));
        assert_eq!(delivery(&room), Some(Delivery::Delivered));
        assert!(room.heed_position("eve", 0, 5, 3_000));
        assert_eq!(room.reached_at("eve", 5), (Some(2_000), Some(3_000)), "each tick keeps when it came");
        assert_eq!(delivery(&room), Some(Delivery::Read));
        assert!(!room.heed_position("eve", 2, 2, 4_000), "a late signal takes nothing back");
        assert!(!room.heed_position("stranger", 9, 9, 4_000), "only members count");
    }

    #[test]
    fn a_room_with_nobody_else_shows_sent_and_others_messages_carry_no_delivery() {
        let mut room = room();
        room.members = vec![member("me", true)];
        assert_eq!(room.reached(), None);
        assert_eq!(room.with_delivery(&own_message(1), None).delivery, Some(Delivery::Sent));
        let theirs = ChatMessage { own: false, ..own_message(1) };
        assert_eq!(room.with_delivery(&theirs, None).delivery, None);
    }
}
