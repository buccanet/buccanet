//! What a device keeps of one room: its MLS group, its place in the room's log, the access
//! token of the current epoch, and what the members wrote.

use std::collections::{BTreeMap, BTreeSet};

use buccanet_protocol::api::{Access, AdminKey, DeviceKind, ReadRoom, RoomPolicy};
use buccanet_protocol::control::RoomControl;
use buccanet_protocol::envelope::RoomRules;
use buccanet_protocol::join_seal::JoinPayload;
use buccanet_protocol::kind::RoomKind;
use buccanet_protocol::person::PersonDevice;
use buccanet_protocol::wake::NotificationLevel;
use serde::{Deserialize, Serialize};

use crate::change_queue::OutgoingChange;
use crate::cold::ColdHistory;
use crate::commits::PendingCommit;
use crate::delivery::{Position, PositionStep};
use crate::events::{ChatMessage, MemberInfo, PendingJoin, Quote};
use crate::marks::Marks;
use crate::media::MediaState;
use crate::mls::Leaf;
use crate::organizing::RoomPrefs;
use crate::outbox::Outgoing;
use crate::persons::KnownPersons;
use crate::photos::Photos;
use crate::profiles::Profiles;
use crate::room_details::{RoomDetails, SettingsEdit};
use crate::system::SystemEvent;

/// This device's pseudonymous admin keys for one room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnAdminKey {
    #[serde(with = "buccanet_protocol::b64")]
    pub key_private: Vec<u8>,
    #[serde(with = "buccanet_protocol::b64")]
    pub key: Vec<u8>,
    #[serde(with = "buccanet_protocol::b64")]
    pub request_private: Vec<u8>,
    #[serde(with = "buccanet_protocol::b64")]
    pub request_key: Vec<u8>,
}

impl OwnAdminKey {
    pub fn public(&self) -> AdminKey {
        AdminKey { key: self.key.clone(), request_key: self.request_key.clone() }
    }
}

/// A join request an admin of this device opened and checked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedRequest {
    pub request_id: String,
    pub payload: JoinPayload,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomState {
    pub room_id: String,
    #[serde(with = "buccanet_protocol::b64")]
    pub group_id: Vec<u8>,
    pub title: Option<String>,
    pub policy: RoomPolicy,
    pub admin: bool,
    pub start_seq: u64,
    /// The last seq of the room's log this device processed.
    pub last_seq: u64,
    /// The last seq the person read here: it drives unread counts and the read position shared.
    pub read_seq: u64,
    /// The MLS epoch this device is at, and the access token of that epoch.
    pub epoch: u64,
    #[serde(with = "buccanet_protocol::b64")]
    pub access: Vec<u8>,
    /// This device's secret for the room's stale tags.
    #[serde(with = "buccanet_protocol::b64")]
    pub member_secret: Vec<u8>,
    pub members: Vec<MemberInfo>,
    pub messages: Vec<ChatMessage>,
    pub pending: Vec<PendingJoin>,
    #[serde(default)]
    pub opened: Vec<OpenedRequest>,
    pub history_imported: bool,
    /// The room has a public listing. Policy and listing come from the MLS group once an admin
    /// committed them there (`settings_in_group`), else from the relay.
    pub listed: bool,
    #[serde(default)]
    pub settings_in_group: bool,
    /// Posts per device and minute the relay accepts here.
    pub post_limit: u32,
    /// The room rules this device holds, from a room admin.
    pub rules: Option<RoomRules>,
    /// This device for a room it created, else the member whose Welcome let it in: the only
    /// admin of a group without an admin list, and the only one whose history share counts.
    pub admin_id: String,
    /// The room admins as the MLS group shows them. Only their commits, titles and rules count.
    pub admins: Vec<String>,
    /// Messages this device sealed in the room's current epoch, the count its stale tags cover.
    pub sealed: u64,
    /// The version of this device's profile last announced in the room; 0 before any.
    pub announced: u64,
    /// The version of this device's person card last announced in the room; 0 before any.
    #[serde(default)]
    pub carded: u64,
    /// The version of this device's photo last sent to the room; 0 before any.
    #[serde(default)]
    pub photo_announced: u64,
    /// The kind the MLS group carries: a direct chat, or a person's devices.
    #[serde(default)]
    pub kind: Option<RoomKind>,
    /// Devices this device invited, whose join requests it approves on its own.
    #[serde(default)]
    pub expected: Vec<PersonDevice>,
    /// The other person of a direct chat.
    #[serde(default)]
    pub peer: Option<String>,
    /// A direct chat whose other person is not a contact: apps show a calm warning with Add and
    /// Block until the person adds it or answers.
    #[serde(default)]
    pub stranger: bool,
    /// The other person's name in a direct chat, from its card, which names the chat before the
    /// person joins it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_name: Option<String>,
    /// The invite links this device made here, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invite_links: Vec<crate::invite_links::InviteLinkInfo>,
    /// This device's admin keys, while it administers the room.
    #[serde(default)]
    pub admin_key: Option<OwnAdminKey>,
    /// The admin keys each admin announced in the room.
    #[serde(default)]
    pub admin_keys: BTreeMap<String, AdminKey>,
    /// This device's admin key waits for another admin to register it with the relay.
    #[serde(default)]
    pub admin_key_unregistered: bool,
    /// Agent texts in a row since a person last wrote, for the room's agent burst.
    #[serde(default)]
    pub agent_run: u32,
    /// This device's commit sent to the relay and not merged yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_commit: Option<PendingCommit>,
    /// How often the room wakes this device and notifies the person.
    #[serde(default)]
    pub notifications: NotificationLevel,
    /// The person chose this room's level; otherwise it follows its category's.
    #[serde(default)]
    pub notifications_chosen: bool,
    /// Members the person silenced here: person ids, or device ids for members with no card.
    #[serde(default)]
    pub silenced: BTreeSet<String>,
    /// When the room last had a message, or was created or joined, in milliseconds since the
    /// epoch. The room list sorts by it.
    #[serde(default)]
    pub activity_ms: u64,
    /// What the person sent here and the relay has not taken yet, in the order it was written.
    #[serde(default)]
    pub outbox: Vec<Outgoing>,
    /// How far each other member received and read, as their signals said.
    #[serde(default)]
    pub positions: BTreeMap<String, Position>,
    /// When this device learned of each member's last advances.
    #[serde(default)]
    pub position_steps: BTreeMap<String, Vec<PositionStep>>,
    /// What the person started writing here and has not sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<String>,
    /// The message the draft answers, so the reply comes back with its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_reply: Option<Quote>,
    /// This person's changes to messages, waiting for the relay.
    #[serde(default)]
    pub changes: Vec<OutgoingChange>,
    /// Reactions, pins, stars and hidden messages.
    #[serde(default)]
    pub marks: Marks,
    /// What the person's settings say of the room: pinned, archived, marked unread, locked, lists.
    #[serde(default)]
    pub prefs: RoomPrefs,
    /// How the bytes of the room's attachments move.
    #[serde(default)]
    pub media: MediaState,
    /// The description, photo and settings its admins set.
    #[serde(default)]
    pub details: RoomDetails,
    /// Older messages, in pages in the media store.
    #[serde(default)]
    pub cold: ColdHistory,
    /// Someone was let in and has not yet received the members' profiles and cards, the room's
    /// details and its recent history: this device sends them on its next start if it stopped.
    #[serde(default)]
    pub welcome_owed: bool,
}

impl RoomState {
    /// The access token of the room's current epoch, as the relay takes it.
    pub fn access(&self) -> Access {
        Access { epoch: self.epoch, access: self.access.clone() }
    }

    /// The room's log to read after the last seq processed.
    pub fn unread(&self) -> ReadRoom {
        ReadRoom { room_id: self.room_id.clone(), access: self.access(), after: self.last_seq }
    }

    pub fn member(&self, device_id: &str) -> Option<&MemberInfo> {
        self.members.iter().find(|member| member.device_id == device_id)
    }

    pub fn is_admin(&self, device_id: &str) -> bool {
        self.admins.iter().any(|admin| admin == device_id)
    }

    /// True for a direct chat this device joined and has not introduced itself in, while it is no
    /// admin yet. The device that let it in makes it an admin with a commit right after the
    /// Welcome, so the device waits for that commit before it sends: a message sealed in the
    /// Welcome's epoch would reach the relay after the commit, which refuses it as stale.
    pub fn awaits_promotion(&self) -> bool {
        self.peer.is_some() && !self.admin && self.announced == 0
    }

    /// Takes the kind the MLS group carries, and the other person of a direct chat.
    pub fn adopt_kind(&mut self, kind: Option<RoomKind>, own_person: Option<&str>) {
        self.peer = match &kind {
            Some(RoomKind::Direct { persons }) => persons.iter().find(|person| Some(person.as_str()) != own_person).cloned(),
            _ => None,
        };
        self.kind = kind;
    }

    /// True when this device administers the room and its group lacks the settings it would
    /// commit: a room made before the settings moved into the group, or one whose agent burst
    /// is the former default.
    pub fn owes_settings(&self) -> bool {
        self.admin && (!self.settings_in_group || self.settings_to_commit(SettingsEdit::default()) != self.settings())
    }

    /// Takes the admins and settings the MLS group carries, and returns the setting changes members
    /// see. A group made before the control has one admin, its creator, and keeps the relay's
    /// settings until an admin commits them.
    pub fn adopt_control(&mut self, control: Option<RoomControl>, me: &str) -> Vec<SystemEvent> {
        let (admins, settings) = match control {
            Some(control) => (control.admins, control.settings),
            None => (vec![self.admin_id.clone()], None),
        };
        // A device's first look at a room takes its settings as they are; any later change, the
        // first settings an admin commits to the group included, shows among the messages.
        let first_look = self.members.is_empty();
        let changes = match settings {
            Some(settings) if !first_look => self.adopt_settings(settings),
            Some(settings) => {
                self.adopt_settings(settings);
                Vec::new()
            }
            None => Vec::new(),
        };
        self.settings_in_group = settings.is_some();
        self.admins = admins;
        self.admin = self.is_admin(me);
        self.admin_keys.retain(|device_id, _| self.admins.contains(device_id));
        if !self.admin {
            self.admin_key = None;
            self.admin_key_unregistered = false;
        }
        changes
    }

    /// Rebuilds the member list from the MLS tree. Names and kinds come from the members'
    /// signed profiles, photos from their signed photos; a member without a profile yet shows
    /// as unverified.
    pub fn reconcile_members(&mut self, leaves: &[Leaf], profiles: &Profiles, persons: &KnownPersons, photos: &Photos) {
        let members: Vec<MemberInfo> = leaves
            .iter()
            .map(|leaf| {
                let device_id = leaf.device_id.clone();
                let (admin, photo, own) = (self.is_admin(&device_id), photos.id_of(&device_id), persons.own.contains(&device_id));
                let person_id = persons.by_device.get(&device_id).cloned();
                let verified = persons.verified.contains(&device_id);
                let invitable = !own && person_id.as_ref().is_some_and(|person| persons.invitable.contains(person));
                let unverified = MemberInfo { admin, person_id, photo, own, verified, invitable, ..MemberInfo::unverified(&device_id) };
                match profiles.get(&device_id) {
                    Some(profile) => MemberInfo { name: profile.name.clone(), kind: profile.kind, ..unverified },
                    None => unverified,
                }
            })
            .collect();
        self.members = members;
    }

    /// Counts an author toward the room's agent burst; false when an agent's text goes past it.
    /// A listed room paces each device instead and keeps no burst.
    pub fn within_burst(&mut self, kind: DeviceKind) -> bool {
        if self.listed {
            return true;
        }
        match kind {
            DeviceKind::Human => {
                self.agent_run = 0;
                true
            }
            DeviceKind::Agent if self.agent_run >= self.policy.agent_burst => false,
            DeviceKind::Agent => {
                self.agent_run += 1;
                true
            }
        }
    }

    /// True when an agent of this device may send now without going past the burst.
    pub fn agent_may_send(&self) -> bool {
        self.listed || self.agent_run < self.policy.agent_burst
    }
}

#[cfg(test)]
pub mod tests {
    use buccanet_protocol::api::{FORMER_DEFAULT_AGENT_BURST, NO_AGENT_BURST};

    use super::*;

    pub fn room() -> RoomState {
        RoomState {
            room_id: "r".into(),
            group_id: vec![1],
            title: None,
            policy: RoomPolicy { approval: true, max_members: 32, agent_burst: 2 },
            admin: false,
            start_seq: 1,
            last_seq: 0,
            read_seq: 0,
            epoch: 0,
            access: vec![0; 32],
            member_secret: vec![0; 32],
            members: vec![],
            messages: vec![],
            pending: vec![],
            opened: vec![],
            history_imported: false,
            listed: false,
            settings_in_group: false,
            post_limit: 120,
            rules: None,
            admin_id: String::new(),
            admins: Vec::new(),
            sealed: 0,
            announced: 0,
            carded: 0,
            photo_announced: 0,
            kind: None,
            expected: Vec::new(),
            peer: None,
            admin_key: None,
            admin_keys: BTreeMap::new(),
            admin_key_unregistered: false,
            agent_run: 0,
            pending_commit: None,
            notifications: NotificationLevel::Every,
            notifications_chosen: false,
            silenced: BTreeSet::new(),
            activity_ms: 0,
            outbox: Vec::new(),
            positions: BTreeMap::new(),
            position_steps: BTreeMap::new(),
            draft: None,
            draft_reply: None,
            changes: Vec::new(),
            marks: Marks::default(),
            prefs: RoomPrefs::default(),
            media: MediaState::default(),
            details: RoomDetails::default(),
            cold: ColdHistory::default(),
            welcome_owed: false,
            stranger: false,
            peer_name: None,
            invite_links: Vec::new(),
        }
    }

    #[test]
    fn agents_stop_after_the_burst_until_a_person_writes() {
        let mut room = room();
        assert!(room.within_burst(DeviceKind::Agent) && room.within_burst(DeviceKind::Agent));
        assert!(!room.agent_may_send() && !room.within_burst(DeviceKind::Agent));
        assert!(room.within_burst(DeviceKind::Human) && room.agent_may_send());
        room.listed = true;
        room.agent_run = 9;
        assert!(room.agent_may_send() && room.within_burst(DeviceKind::Agent));
    }

    #[test]
    fn an_admin_lifts_the_former_default_burst_and_keeps_a_chosen_one() {
        let mut room = room();
        room.admin = true;
        room.settings_in_group = true;
        room.policy.agent_burst = FORMER_DEFAULT_AGENT_BURST;
        assert!(room.owes_settings());
        assert_eq!(room.settings_to_commit(SettingsEdit::default()).policy.agent_burst, NO_AGENT_BURST);
        room.policy.agent_burst = 12;
        assert!(!room.owes_settings());
        assert_eq!(room.settings_to_commit(SettingsEdit { listed: Some(true), ..SettingsEdit::default() }).policy.agent_burst, 12);
        room.admin = false;
        room.policy.agent_burst = FORMER_DEFAULT_AGENT_BURST;
        assert!(!room.owes_settings());
    }
}
