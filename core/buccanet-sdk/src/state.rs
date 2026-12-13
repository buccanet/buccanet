//! Everything a device keeps between runs, serialized as one opaque blob.

use std::collections::BTreeMap;

use buccanet_protocol::api::{DeviceKind, Limits};
use buccanet_protocol::certificate::DeviceCertificate;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::contacts::Contacts;
use crate::direct::HeldInvitation;
use crate::error::SdkError;
use crate::handles::LeftHandle;
use crate::mls::StorageSnapshot;
use crate::persons::{Cards, OwnPerson};
use crate::photos::Photos;
use crate::prefs::Prefs;
use crate::privacy::Privacy;
use crate::profiles::Profiles;
use crate::room_state::RoomState;
use crate::trust::Pins;
use crate::wakes::Wakes;

/// Version 2 follows rooms through their log and epoch tokens; version 1 had a device inbox.
const STATE_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub device_id: String,
    pub token: String,
    pub name: String,
    pub kind: DeviceKind,
    pub relay_url: String,
    #[serde(with = "buccanet_protocol::b64")]
    pub public_key: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Owner {
    pub device_id: String,
    /// The owner's signing key: a request with another key is not approved automatically.
    #[serde(with = "buccanet_protocol::b64")]
    pub public_key: Vec<u8>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoApprove {
    /// Devices this device always lets in, such as the human who runs an agent.
    #[serde(default)]
    pub owners: Vec<Owner>,
}

/// The relay's keys as this device first saw them, and the limits it counts.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayKeys {
    #[serde(with = "buccanet_protocol::b64")]
    pub certificate_key: Vec<u8>,
    #[serde(with = "buccanet_protocol::b64")]
    pub credential_key: Vec<u8>,
    pub limits: Limits,
}

/// Today's anonymous credential and the counters it presented, per context.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wallet {
    pub day: u64,
    #[serde(default, with = "buccanet_protocol::b64")]
    pub credential: Vec<u8>,
    /// Context to the next counter to present in it.
    #[serde(default)]
    pub counters: BTreeMap<String, u32>,
}

/// An Ed25519 key pair this device holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyPair {
    #[serde(with = "buccanet_protocol::b64")]
    pub private: Vec<u8>,
    #[serde(with = "buccanet_protocol::b64")]
    pub public: Vec<u8>,
}

/// A join request this device sent and follows with its secret.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnRequest {
    pub room_id: String,
    pub request_id: String,
    #[serde(with = "buccanet_protocol::b64")]
    pub secret: Vec<u8>,
    /// The room's name as the invitation gave it, shown from the moment of joining until the
    /// admin's history share confirms it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// A state as it is saved: its fields, then the MLS storage beside them.
#[derive(Serialize)]
struct Saved<'a> {
    #[serde(flatten)]
    state: &'a Persisted,
    mls: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Persisted {
    pub version: u32,
    pub identity: Identity,
    pub relay: Option<RelayKeys>,
    pub certificate: Option<DeviceCertificate>,
    #[serde(default)]
    pub wallet: Wallet,
    pub rooms: BTreeMap<String, RoomState>,
    pub auto_approve: AutoApprove,
    /// Join requests this device waits on: a Welcome for any other room is refused.
    #[serde(default)]
    pub requests: Vec<OwnRequest>,
    #[serde(default)]
    pub pins: Pins,
    /// Signed profiles of this device and of the members it shares a room with.
    #[serde(default)]
    pub profiles: Profiles,
    /// Signed photos of this device and of the members it shares a room with.
    #[serde(default)]
    pub photos: Photos,
    /// The key that owned this device's slug before each slug had its own; the first slug it lists again takes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listing_key: Option<KeyPair>,
    /// The key that owns each slug this device lists, so it can move the slug to another room. One key per slug keeps
    /// the relay from telling that one device listed several rooms.
    #[serde(default)]
    pub listing_keys: BTreeMap<String, KeyPair>,
    #[serde(default)]
    pub privacy: Privacy,
    /// The person this device belongs to, the cards of the people it met, and its contacts.
    #[serde(default)]
    pub person: Option<OwnPerson>,
    #[serde(default)]
    pub cards: Cards,
    #[serde(default)]
    pub contacts: Contacts,
    /// Invitations from persons that are not contacts, waiting for an answer.
    #[serde(default)]
    pub invitations: Vec<HeldInvitation>,
    /// The friend names this device left that may still be live, so deleting the device takes them back.
    #[serde(default)]
    pub handles: Vec<LeftHandle>,
    /// Where this device receives pushes, and the wake handles it left with the relay.
    #[serde(default)]
    pub wakes: Wakes,
    /// The person's own settings, shared by its devices.
    #[serde(default)]
    pub prefs: Prefs,
    /// The MLS storage, in a saved state only: a device holds it in its MLS engine, so the field
    /// stays empty while it runs and `encode` writes the engine's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mls: Vec<(String, String)>,
}

/// A state saved by Buccanet 1: the device's identity and keys carry over; its rooms lived on a
/// relay protocol that no longer runs, so the device leaves them.
pub struct Upgraded {
    pub identity: Identity,
    pub snapshot: StorageSnapshot,
    pub old_groups: Vec<Vec<u8>>,
    pub owners: AutoApprove,
}

pub enum Decoded {
    Current(Box<Persisted>, StorageSnapshot),
    Upgraded(Upgraded),
}

/// A room saved before read positions counts everything it had processed as read.
fn carry_read_positions(value: &mut Value) {
    let Some(rooms) = value.get_mut("rooms").and_then(Value::as_object_mut) else { return };
    for room in rooms.values_mut().filter_map(Value::as_object_mut) {
        if !room.contains_key("readSeq") {
            let last = room.get("lastSeq").cloned().unwrap_or(Value::from(0));
            room.insert("readSeq".into(), last);
        }
    }
}

/// Names each message saved before messages had ids by its place in the log.
fn name_messages(value: &mut Value) {
    let Some(rooms) = value.get_mut("rooms").and_then(Value::as_object_mut) else { return };
    let messages = rooms.values_mut().filter_map(|room| room.get_mut("messages")).filter_map(Value::as_array_mut).flatten();
    for message in messages.filter_map(Value::as_object_mut) {
        if !message.contains_key("id") {
            let seq = message.get("seq").and_then(Value::as_u64).unwrap_or(0);
            message.insert("id".into(), Value::from(buccanet_protocol::message::log_message_id(seq)));
        }
    }
}

impl Persisted {
    pub fn new(identity: Identity) -> Self {
        Self {
            version: STATE_VERSION,
            identity,
            relay: None,
            certificate: None,
            wallet: Wallet::default(),
            rooms: BTreeMap::new(),
            auto_approve: AutoApprove::default(),
            requests: Vec::new(),
            pins: Pins::new(),
            profiles: Profiles::new(),
            photos: Photos::default(),
            listing_key: None,
            listing_keys: BTreeMap::new(),
            privacy: Privacy::default(),
            person: None,
            cards: Cards::new(),
            contacts: Contacts::default(),
            invitations: Vec::new(),
            handles: Vec::new(),
            wakes: Wakes::default(),
            prefs: Prefs::default(),
            mls: Vec::new(),
        }
    }

    /// The saved form of the state with the MLS storage: written straight from the state, with no
    /// copy of it, since a device saves after each change before showing it.
    pub fn encode(&self, snapshot: StorageSnapshot) -> Result<Vec<u8>, SdkError> {
        let mls: Vec<(String, String)> =
            snapshot.iter().map(|(key, value)| (buccanet_protocol::b64::encode(key), buccanet_protocol::b64::encode(value))).collect();
        serde_json::to_vec(&Saved { state: self, mls }).map_err(|error| SdkError::State(error.to_string()))
    }

    pub fn decode(bytes: &[u8]) -> Result<Decoded, SdkError> {
        let value: Value = serde_json::from_slice(bytes).map_err(|error| SdkError::State(error.to_string()))?;
        match value.get("version").and_then(Value::as_u64) {
            Some(1) => upgrade(value).map(Decoded::Upgraded),
            Some(2) => {
                let mut value = value;
                carry_read_positions(&mut value);
                name_messages(&mut value);
                let mut persisted: Persisted = serde_json::from_value(value).map_err(|error| SdkError::State(error.to_string()))?;
                let snapshot = snapshot_of(std::mem::take(&mut persisted.mls))?;
                Ok(Decoded::Current(Box::new(persisted), snapshot))
            }
            other => Err(SdkError::State(format!("state version {other:?} is not supported"))),
        }
    }
}

fn snapshot_of(mls: Vec<(String, String)>) -> Result<StorageSnapshot, SdkError> {
    mls.into_iter().map(|(key, value)| Ok((decode_b64(&key)?, decode_b64(&value)?))).collect()
}

fn state_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::State(error.to_string())
}

fn upgrade(value: Value) -> Result<Upgraded, SdkError> {
    let field = |name: &str| value.get(name).cloned().unwrap_or(Value::Null);
    let identity: Identity = serde_json::from_value(field("identity")).map_err(state_error)?;
    let owners: AutoApprove = serde_json::from_value(field("autoApprove")).unwrap_or_default();
    let mls: Vec<(String, String)> = serde_json::from_value(field("mls")).map_err(state_error)?;
    let old_groups = field("rooms")
        .as_object()
        .map(|rooms| rooms.values().filter_map(|room| room.get("groupId")?.as_str().and_then(|id| decode_b64(id).ok())).collect())
        .unwrap_or_default();
    Ok(Upgraded { identity, snapshot: snapshot_of(mls)?, old_groups, owners })
}

fn decode_b64(text: &str) -> Result<Vec<u8>, SdkError> {
    buccanet_protocol::b64::decode(text).map_err(|error| SdkError::State(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privacy::Audience;

    #[test]
    fn a_first_version_state_keeps_its_identity_and_leaves_its_rooms() {
        let old = serde_json::json!({
            "version": 1,
            "identity": { "deviceId": "d", "token": "t", "name": "Ada", "kind": "agent", "relayUrl": "https://r", "publicKey": "AAAA" },
            "cursor": 9,
            "rooms": { "r1": { "groupId": "AQI" } },
            "autoApprove": { "owners": [ { "deviceId": "o", "publicKey": "BBBB" } ] },
            "mls": [ ["AQ", "Ag"] ]
        });
        let Decoded::Upgraded(upgraded) = Persisted::decode(&serde_json::to_vec(&old).unwrap()).unwrap() else {
            panic!("expected an upgrade")
        };
        assert_eq!(upgraded.identity.name, "Ada");
        assert_eq!(upgraded.old_groups, vec![vec![1, 2]]);
        assert_eq!(upgraded.owners.owners[0].device_id, "o");
        assert_eq!(upgraded.snapshot, vec![(vec![1], vec![2])]);
    }

    #[test]
    fn a_state_saved_with_presence_switched_off_keeps_it_off_for_everyone() {
        let old = serde_json::json!({
            "version": 2,
            "identity": { "deviceId": "d", "token": "t", "name": "Ada", "kind": "human", "relayUrl": "https://r", "publicKey": "AAAA" },
            "relay": null,
            "certificate": null,
            "rooms": {},
            "autoApprove": {},
            "privacy": { "shareTyping": false, "shareRead": true, "sharePresence": false }
        });
        let Decoded::Current(persisted, _) = Persisted::decode(&serde_json::to_vec(&old).unwrap()).unwrap() else {
            panic!("expected a current state")
        };
        let privacy = persisted.privacy;
        assert!(!privacy.share_typing && privacy.share_read);
        assert_eq!((privacy.presence, privacy.photo), (Audience::Nobody, Audience::Everyone));
    }
}
