//! The room kind, carried in the MLS group context extension `0xF0AE` of direct chats and of a
//! person's devices (`buccanet_protocol::kind`). It is set when the group is made and required of
//! every member.

use buccanet_protocol::ROOM_KIND_EXTENSION;
use buccanet_protocol::kind::RoomKind;
use openmls::prelude::*;

use super::MlsEngine;
use super::admins::required_with;
use crate::error::SdkError;

pub fn kind_in(extensions: &Extensions<GroupContext>) -> Result<Option<RoomKind>, SdkError> {
    extensions
        .unknown(ROOM_KIND_EXTENSION)
        .map(|extension| RoomKind::decode(&extension.0).map_err(|error| SdkError::Mls(format!("room kind: {error}"))))
        .transpose()
}

/// `extensions` with `kind`, required of every member.
pub fn with_kind(mut extensions: Extensions<GroupContext>, kind: &RoomKind) -> Result<Extensions<GroupContext>, SdkError> {
    let required = required_with(&extensions, ROOM_KIND_EXTENSION);
    extensions.add_or_replace(Extension::RequiredCapabilities(required)).map_err(SdkError::mls)?;
    extensions.add_or_replace(Extension::Unknown(ROOM_KIND_EXTENSION, UnknownExtension(kind.encode()))).map_err(SdkError::mls)?;
    Ok(extensions)
}

impl MlsEngine {
    /// The group's kind, or None for an ordinary group.
    pub fn kind(&self, group_id: &[u8]) -> Result<Option<RoomKind>, SdkError> {
        kind_in(self.load(group_id)?.extensions())
    }
}
