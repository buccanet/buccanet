//! What the MLS group context extension `ROOM_KIND_EXTENSION` carries: the kind of a room that is
//! not an ordinary group. It is set when the group is made and never changes, and it is required
//! of every member, so a client that does not know it cannot be added.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RoomKind {
    /// A direct chat between two persons, with all their devices.
    Direct { persons: [String; 2] },
    /// The devices of one person, which share its contacts and its mailbox.
    Devices { person: String },
}

impl RoomKind {
    pub fn decode(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }

    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("a room kind always serializes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_have_a_stable_form() {
        let direct = RoomKind::Direct { persons: ["ada".into(), "bob".into()] };
        assert_eq!(String::from_utf8(direct.encode()).unwrap(), r#"{"type":"direct","persons":["ada","bob"]}"#);
        assert_eq!(RoomKind::decode(&direct.encode()).unwrap(), direct);
        let devices = RoomKind::Devices { person: "ada".into() };
        assert_eq!(RoomKind::decode(&devices.encode()).unwrap(), devices);
        assert!(RoomKind::decode(br#"{"type":"guild"}"#).is_err());
    }
}
