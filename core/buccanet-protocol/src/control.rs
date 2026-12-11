//! What the MLS group context extension `ADMINS_EXTENSION` carries: the room's admins, its policy
//! and whether it is listed. Only an admin's commit changes it, and every member reads it from
//! the group, so the relay can change none of them.

use serde::{Deserialize, Serialize};

use crate::api::RoomPolicy;

/// A room's policy and listing, as its admins last committed them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomSettings {
    pub policy: RoomPolicy,
    pub listed: bool,
    /// Only the room's admins write; members still react, vote and answer events.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub admins_only: bool,
    /// Messages written while it is set disappear this many seconds after they were received;
    /// 0 keeps them.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub disappearing_secs: u32,
    /// The admin who lets someone in shares the room's latest messages with them; true unless an
    /// admin turned it off.
    #[serde(default = "shared", skip_serializing_if = "is_shared")]
    pub share_history: bool,
}

fn is_zero(secs: &u32) -> bool {
    *secs == 0
}

fn shared() -> bool {
    true
}

fn is_shared(share: &bool) -> bool {
    *share
}

impl RoomSettings {
    /// A room's settings with nothing beyond its policy and listing.
    pub fn new(policy: RoomPolicy, listed: bool) -> Self {
        Self { policy, listed, admins_only: false, disappearing_secs: 0, share_history: true }
    }
}

/// The extension's content. Groups made before the settings moved into MLS carry the admin list
/// alone; an admin of such a room writes its settings on the next start of its client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomControl {
    pub admins: Vec<String>,
    pub settings: Option<RoomSettings>,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Wire {
    Control {
        admins: Vec<String>,
        #[serde(flatten)]
        settings: RoomSettings,
    },
    /// The form before the settings: a JSON array of device ids.
    Admins(Vec<String>),
}

impl RoomControl {
    pub fn decode(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        Ok(match serde_json::from_slice(bytes)? {
            Wire::Control { admins, settings } => Self { admins, settings: Some(settings) },
            Wire::Admins(admins) => Self { admins, settings: None },
        })
    }

    /// Always the current form, so every write carries the settings.
    pub fn encode(admins: &[String], settings: RoomSettings) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(&Wire::Control { admins: admins.to_vec(), settings })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> RoomSettings {
        RoomSettings::new(RoomPolicy { approval: false, max_members: 8, agent_burst: 3 }, true)
    }

    #[test]
    fn the_current_form_carries_admins_and_settings() {
        let bytes = RoomControl::encode(&["ada".into(), "bob".into()], settings()).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(text, r#"{"admins":["ada","bob"],"policy":{"approval":false,"maxMembers":8,"agentBurst":3},"listed":true}"#);
        assert_eq!(
            RoomControl::decode(&bytes).unwrap(),
            RoomControl { admins: vec!["ada".into(), "bob".into()], settings: Some(settings()) }
        );
    }

    #[test]
    fn newer_settings_travel_only_when_set_and_older_forms_keep_their_defaults() {
        let set = RoomSettings { admins_only: true, disappearing_secs: 86_400, share_history: false, ..settings() };
        let bytes = RoomControl::encode(&["ada".into()], set).unwrap();
        assert_eq!(RoomControl::decode(&bytes).unwrap().settings, Some(set));
        let older = br#"{"admins":["ada"],"policy":{"approval":false,"maxMembers":8,"agentBurst":3},"listed":true}"#;
        assert_eq!(RoomControl::decode(older).unwrap().settings, Some(settings()), "history is shared unless turned off");
    }

    #[test]
    fn an_admin_list_alone_has_no_settings() {
        let control = RoomControl::decode(br#"["ada"]"#).unwrap();
        assert_eq!(control, RoomControl { admins: vec!["ada".into()], settings: None });
    }

    #[test]
    fn anything_else_is_refused() {
        assert!(RoomControl::decode(br#"{"admins":["ada"]}"#).is_err());
        assert!(RoomControl::decode(b"not json").is_err());
    }
}
