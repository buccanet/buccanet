//! What a room's admins set beyond its title and rules: a description, a photo, and settings
//! committed in the MLS group, so the relay changes none of them: only admins write, messages
//! that disappear, and whether new members receive the latest messages.

use buccanet_protocol::api::{FORMER_DEFAULT_AGENT_BURST, NO_AGENT_BURST, RoomPolicy};
use buccanet_protocol::control::RoomSettings;
use buccanet_protocol::envelope::Envelope;
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::error::SdkError;
use crate::events::{ClientEvent, RoomInfo};
use crate::processing::Outcome;
use crate::room_state::RoomState;
use crate::system::SystemEvent;

/// The longest a message may be set to last before it disappears: a year.
pub(crate) const DISAPPEARING_MAX_SECS: u32 = 365 * 86_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomDetails {
    #[serde(default)]
    pub description: Option<String>,
    /// The room's photo, a JPEG, PNG or WebP of 64 KB at most.
    #[serde(default, with = "buccanet_protocol::b64")]
    pub photo: Vec<u8>,
    #[serde(default)]
    pub admins_only: bool,
    #[serde(default)]
    pub disappearing_secs: u32,
    #[serde(default = "shared")]
    pub share_history: bool,
}

fn shared() -> bool {
    true
}

impl Default for RoomDetails {
    fn default() -> Self {
        Self { description: None, photo: Vec::new(), admins_only: false, disappearing_secs: 0, share_history: true }
    }
}

/// What an admin changes of a room's settings; none leaves a setting as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsEdit {
    pub listed: Option<bool>,
    pub admins_only: Option<bool>,
    pub disappearing_secs: Option<u32>,
    pub share_history: Option<bool>,
    /// New members wait for an admin's approval.
    #[serde(default)]
    pub approval: Option<bool>,
    /// The most members the room holds, from 2 to 1000 and no fewer than it holds now.
    #[serde(default)]
    pub max_members: Option<u32>,
    /// Agent texts in a row before a person writes, from 1 to 10,000, or `NO_AGENT_BURST`.
    #[serde(default)]
    pub agent_burst: Option<u32>,
}

impl SettingsEdit {
    /// The policy `held` becomes with this edit.
    fn policy(&self, held: RoomPolicy) -> RoomPolicy {
        RoomPolicy {
            approval: self.approval.unwrap_or(held.approval),
            max_members: self.max_members.unwrap_or(held.max_members),
            agent_burst: self.agent_burst.unwrap_or(held.agent_burst),
        }
    }
}

/// The lines members see for a change of policy. The agent burst an admin's client lifts from
/// the former default on its own is no choice of anyone's, so it shows no line.
fn policy_changes(held: RoomPolicy, new: RoomPolicy) -> Vec<SystemEvent> {
    let mut changes = Vec::new();
    if held.approval != new.approval {
        changes.push(SystemEvent::Approval { on: new.approval });
    }
    if held.max_members != new.max_members {
        changes.push(SystemEvent::MemberLimit { max: new.max_members });
    }
    let lifted = held.agent_burst == FORMER_DEFAULT_AGENT_BURST && new.agent_burst == NO_AGENT_BURST;
    if held.agent_burst != new.agent_burst && !lifted {
        changes.push(SystemEvent::AgentBurst { burst: new.agent_burst });
    }
    changes
}

impl RoomState {
    pub fn settings(&self) -> RoomSettings {
        let details = &self.details;
        RoomSettings {
            policy: self.policy,
            listed: self.listed,
            admins_only: details.admins_only,
            disappearing_secs: details.disappearing_secs,
            share_history: details.share_history,
        }
    }

    /// The settings an admin commits, with `edit` applied. A room still holding the agent burst
    /// every room had by default until 10 December 2026 gets no limit, the default since.
    pub fn settings_to_commit(&self, edit: SettingsEdit) -> RoomSettings {
        let lifted = self.policy.agent_burst == FORMER_DEFAULT_AGENT_BURST;
        let agent_burst = if lifted { NO_AGENT_BURST } else { self.policy.agent_burst };
        let held = self.settings();
        RoomSettings {
            policy: edit.policy(RoomPolicy { agent_burst, ..self.policy }),
            listed: edit.listed.unwrap_or(held.listed),
            admins_only: edit.admins_only.unwrap_or(held.admins_only),
            disappearing_secs: edit.disappearing_secs.unwrap_or(held.disappearing_secs),
            share_history: edit.share_history.unwrap_or(held.share_history),
        }
    }

    /// Takes the settings the group carries, and says what changed for the members to see.
    pub fn adopt_settings(&mut self, settings: RoomSettings) -> Vec<SystemEvent> {
        let mut changes = policy_changes(self.policy, settings.policy);
        let details = &mut self.details;
        if details.admins_only != settings.admins_only {
            changes.push(SystemEvent::AdminsOnly { on: settings.admins_only });
        }
        if details.disappearing_secs != settings.disappearing_secs {
            changes.push(SystemEvent::Disappearing { secs: settings.disappearing_secs });
        }
        if details.share_history != settings.share_history {
            changes.push(SystemEvent::HistorySharing { on: settings.share_history });
        }
        (details.admins_only, details.disappearing_secs, details.share_history) =
            (settings.admins_only, settings.disappearing_secs, settings.share_history);
        (self.policy, self.listed) = (settings.policy, settings.listed);
        changes
    }

    /// True when a member may write here: everyone, or only admins when the room says so.
    pub fn may_write(&self, device_id: &str) -> bool {
        !self.details.admins_only || self.is_admin(device_id)
    }
}

impl Client {
    /// Changes a room's settings as its admin: only admins write, messages that disappear after
    /// `disappearing_secs` (0 keeps them), history shared with new members, and its policy:
    /// approval of new members, the member cap and the agent burst (`room_policy.rs`).
    pub async fn set_room_settings(&self, room_id: &str, edit: SettingsEdit) -> Result<RoomInfo, SdkError> {
        if edit.disappearing_secs.is_some_and(|secs| secs > DISAPPEARING_MAX_SECS) {
            return Err(SdkError::Invalid("messages last a year at most".into()));
        }
        let before = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            room.check_policy_edit(&edit)?;
            room.policy
        };
        self.commit_settings(room_id, edit).await?;
        self.follow_policy(room_id, before).await?;
        self.room(room_id).await
    }

    /// Sets a room's description as its admin; an empty one removes it.
    pub async fn set_room_description(&self, room_id: &str, description: &str) -> Result<RoomInfo, SdkError> {
        let (title, admin) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            (room.title.clone().unwrap_or_default(), room.admin)
        };
        if !admin {
            return Err(SdkError::Invalid("only a room admin can describe it".into()));
        }
        let description = (!description.trim().is_empty()).then(|| description.to_string());
        self.post_room_meta(room_id, Envelope::RoomMeta { title, description }).await
    }

    /// Sets a room's photo as its admin, a JPEG, PNG or WebP of 64 KB at most; empty removes it.
    pub async fn set_room_photo(&self, room_id: &str, bytes: Vec<u8>) -> Result<RoomInfo, SdkError> {
        if !self.inner.lock().await.room(room_id)?.admin {
            return Err(SdkError::Invalid("only a room admin can change its photo".into()));
        }
        self.post_room_meta(room_id, Envelope::RoomPhoto { bytes }).await
    }

    /// The image of a room's photo, if it has one.
    pub async fn room_photo(&self, room_id: &str) -> Result<Option<Vec<u8>>, SdkError> {
        let inner = self.inner.lock().await;
        let photo = &inner.room(room_id)?.details.photo;
        Ok((!photo.is_empty()).then(|| photo.clone()))
    }

    /// Posts a title and description, or a photo, then applies it here as the members do, so
    /// this device's timeline shows the same line about the change as theirs.
    pub(crate) async fn post_room_meta(&self, room_id: &str, envelope: Envelope) -> Result<RoomInfo, SdkError> {
        let accepted = self.send_envelope(room_id, &envelope).await?;
        let (outcome, info) = {
            let mut inner = self.inner.lock().await;
            let outcome = on_room_meta(inner.room_mut(room_id)?, accepted.seq, envelope);
            let info = inner.room(room_id)?.info();
            self.persist(&inner);
            (outcome, info)
        };
        self.deliver(outcome).await;
        Ok(info)
    }
}

/// A title and description, or a photo, from a room admin, with what members see of the change.
pub fn on_room_meta(room: &mut RoomState, seq: u64, envelope: Envelope) -> Outcome {
    let mut events = Vec::new();
    match envelope {
        Envelope::RoomMeta { title, description } => {
            if room.title.as_deref() != Some(title.as_str()) {
                events.push(SystemEvent::TitleChanged { title: title.clone() });
            }
            if room.details.description != description {
                events.push(SystemEvent::DescriptionChanged);
            }
            (room.title, room.details.description) = (Some(title), description);
        }
        Envelope::RoomPhoto { bytes } => {
            room.details.photo = bytes;
            events.push(SystemEvent::PhotoChanged);
        }
        _ => return Outcome::default(),
    }
    let mut outcome = Outcome::default();
    for event in events {
        outcome.events.push(ClientEvent::Message { message: room.note(seq, event) });
    }
    outcome.events.push(ClientEvent::RoomUpdated { room: room.info() });
    outcome
}
