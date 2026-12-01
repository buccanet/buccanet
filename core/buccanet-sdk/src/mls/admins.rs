//! The room admin list, carried in the MLS group context extension `0xF0AD`.

use buccanet_protocol::ADMINS_EXTENSION;
use openmls::prelude::*;

use super::{MlsEngine, serialize};
use crate::error::SdkError;

/// What every leaf this device creates supports beyond the defaults: the admin list.
pub fn capabilities() -> Capabilities {
    Capabilities::builder().extensions(vec![ExtensionType::Unknown(ADMINS_EXTENSION)]).build()
}

pub fn admins_in(extensions: &Extensions<GroupContext>) -> Result<Option<Vec<String>>, SdkError> {
    extensions
        .unknown(ADMINS_EXTENSION)
        .map(|extension| serde_json::from_slice(&extension.0).map_err(|error| SdkError::Mls(format!("admin list: {error}"))))
        .transpose()
}

/// The group's extensions with `admins` as its admin list, required of every member.
pub fn with_admins(group: &MlsGroup, admins: &[String]) -> Result<Extensions<GroupContext>, SdkError> {
    let mut extensions = group.extensions().clone();
    let required = RequiredCapabilitiesExtension::new(&[ExtensionType::Unknown(ADMINS_EXTENSION)], &[], &[]);
    let list = serde_json::to_vec(admins).map_err(|error| SdkError::Mls(error.to_string()))?;
    extensions.add_or_replace(Extension::RequiredCapabilities(required)).map_err(SdkError::mls)?;
    extensions.add_or_replace(Extension::Unknown(ADMINS_EXTENSION, UnknownExtension(list))).map_err(SdkError::mls)?;
    Ok(extensions)
}

impl MlsEngine {
    /// The group's admin list, or None while its creator is its only admin.
    pub fn admins(&self, group_id: &[u8]) -> Result<Option<Vec<String>>, SdkError> {
        admins_in(self.load(group_id)?.extensions())
    }

    /// Stages a commit that replaces the admin list; returns it to send.
    pub fn set_admins(&self, group_id: &[u8], admins: &[String]) -> Result<Vec<u8>, SdkError> {
        let mut group = self.load(group_id)?;
        let extensions = with_admins(&group, admins)?;
        let (commit, _, _) = group.update_group_context_extensions(&self.provider, extensions, &self.signer).map_err(SdkError::mls)?;
        serialize(&commit)
    }
}
