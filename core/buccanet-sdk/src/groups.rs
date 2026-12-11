//! A group made in one go from what the person chose step by step: its people, then its name,
//! description, photo and settings. Everything is checked before the room exists, so a mistake
//! never leaves a half made room behind.

use buccanet_protocol::api::RoomPolicy;
use buccanet_protocol::envelope::Envelope;
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::error::SdkError;
use crate::events::RoomInfo;
use crate::room_details::{DISAPPEARING_MAX_SECS, SettingsEdit};

/// What the person chose for a new group.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupDraft {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    /// A JPEG, PNG or WebP of 64 KB at most, in unpadded URL safe base64 in JSON; empty for none.
    #[serde(default, with = "buccanet_protocol::b64")]
    pub photo: Vec<u8>,
    #[serde(default)]
    pub policy: RoomPolicy,
    #[serde(default)]
    pub settings: SettingsEdit,
    /// The persons invited, by person id, from the person's contacts or the people it shares a
    /// room with.
    #[serde(default)]
    pub persons: Vec<String>,
}

impl GroupDraft {
    /// The reason the relay or the members would refuse this group, if any.
    fn check(&self) -> Result<(), SdkError> {
        let invalid = |reason: &str| Err(SdkError::Invalid(reason.into()));
        if self.title.trim().is_empty() {
            return invalid("a group needs a name");
        }
        let meta = Envelope::RoomMeta { title: self.title.clone(), description: self.description.clone() };
        if let Err(error) = meta.encode() {
            return Err(SdkError::Invalid(error.to_string()));
        }
        if let Err(error) = (Envelope::RoomPhoto { bytes: self.photo.clone() }).encode() {
            return Err(SdkError::Invalid(error.to_string()));
        }
        if self.settings.disappearing_secs.is_some_and(|secs| secs > DISAPPEARING_MAX_SECS) {
            return invalid("messages last a year at most");
        }
        Ok(())
    }
}

impl Client {
    /// Creates a group with its name, description, photo and settings, and invites its persons
    /// through their sealed mailboxes.
    pub async fn create_group(&self, draft: GroupDraft) -> Result<RoomInfo, SdkError> {
        draft.check()?;
        {
            let inner = self.inner.lock().await;
            draft.persons.iter().try_for_each(|person| inner.invitable_card(person).map(|_| ()))?;
        }
        let room_id = self.create_room(Some(draft.title.trim().to_string()), draft.policy).await?.room_id;
        if let Some(description) = draft.description.as_deref().filter(|text| !text.trim().is_empty()) {
            self.set_room_description(&room_id, description).await?;
        }
        if !draft.photo.is_empty() {
            self.set_room_photo(&room_id, draft.photo).await?;
        }
        if draft.settings != SettingsEdit::default() {
            self.set_room_settings(&room_id, draft.settings).await?;
        }
        if !draft.persons.is_empty() {
            self.invite_contacts(&room_id, &draft.persons).await?;
        }
        self.room(&room_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_without_a_name_or_with_a_photo_that_is_no_image_is_refused_before_it_exists() {
        assert!(GroupDraft::default().check().is_err());
        let named = GroupDraft { title: "Crew".into(), ..GroupDraft::default() };
        assert!(named.check().is_ok());
        assert!(GroupDraft { photo: vec![1, 2, 3], ..named.clone() }.check().is_err());
        let forever = SettingsEdit { disappearing_secs: Some(DISAPPEARING_MAX_SECS + 1), ..SettingsEdit::default() };
        assert!(GroupDraft { settings: forever, ..named }.check().is_err());
    }
}
