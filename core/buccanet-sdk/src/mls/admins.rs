//! The room's control, carried in the MLS group context extension `0xF0AD`: its admins, its
//! policy and its listing (`buccanet_protocol::control`).

use buccanet_protocol::control::{RoomControl, RoomSettings};
use buccanet_protocol::{ADMINS_EXTENSION, ROOM_KIND_EXTENSION};
use openmls::prelude::*;

use super::{MlsEngine, identity_of, serialize};
use crate::error::SdkError;

/// What every leaf this device creates supports beyond the defaults: the control extension and
/// the room kind.
pub fn capabilities() -> Capabilities {
    Capabilities::builder().extensions(vec![ExtensionType::Unknown(ADMINS_EXTENSION), ExtensionType::Unknown(ROOM_KIND_EXTENSION)]).build()
}

/// The extension types `extensions` already requires of every member, with `extra` added: a
/// group requires each extension its context carries, so a commit that replaced the list with
/// one type only would be refused.
pub fn required_with(extensions: &Extensions<GroupContext>, extra: u16) -> RequiredCapabilitiesExtension {
    let mut types: Vec<ExtensionType> =
        extensions.required_capabilities().map(|required| required.extension_types().to_vec()).unwrap_or_default();
    if !types.contains(&ExtensionType::Unknown(extra)) {
        types.push(ExtensionType::Unknown(extra));
    }
    RequiredCapabilitiesExtension::new(&types, &[], &[])
}

pub fn control_in(extensions: &Extensions<GroupContext>) -> Result<Option<RoomControl>, SdkError> {
    extensions
        .unknown(ADMINS_EXTENSION)
        .map(|extension| RoomControl::decode(&extension.0).map_err(|error| SdkError::Mls(format!("room control: {error}"))))
        .transpose()
}

/// `extensions` with the control extension set to `admins` and `settings`, required of every member.
pub fn with_control(
    mut extensions: Extensions<GroupContext>,
    admins: &[String],
    settings: RoomSettings,
) -> Result<Extensions<GroupContext>, SdkError> {
    let required = required_with(&extensions, ADMINS_EXTENSION);
    let content = RoomControl::encode(admins, settings).map_err(|error| SdkError::Mls(error.to_string()))?;
    extensions.add_or_replace(Extension::RequiredCapabilities(required)).map_err(SdkError::mls)?;
    extensions.add_or_replace(Extension::Unknown(ADMINS_EXTENSION, UnknownExtension(content))).map_err(SdkError::mls)?;
    Ok(extensions)
}

impl MlsEngine {
    /// The group's control, or None for a group made before it, whose creator is its only admin.
    pub fn control(&self, group_id: &[u8]) -> Result<Option<RoomControl>, SdkError> {
        control_in(self.load(group_id)?.extensions())
    }

    /// The group context extensions of a new group: its creator as the one admin, and `settings`.
    pub(super) fn initial_control(&self, settings: RoomSettings) -> Result<Extensions<GroupContext>, SdkError> {
        with_control(Extensions::empty(), &[identity_of(&self.credential.credential)], settings)
    }

    /// Stages a commit that replaces the admin list and the settings; returns it to send.
    pub fn set_control(&self, group_id: &[u8], admins: &[String], settings: RoomSettings) -> Result<Vec<u8>, SdkError> {
        let mut group = self.load(group_id)?;
        let extensions = with_control(group.extensions().clone(), admins, settings)?;
        let (commit, _, _) = group.update_group_context_extensions(&self.provider, extensions, &self.signer).map_err(SdkError::mls)?;
        serialize(&commit)
    }
}
