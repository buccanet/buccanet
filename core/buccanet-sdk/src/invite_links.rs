//! The invite links a device made, so the person sees them and an admin revokes one. The relay
//! knows an invite by its id; the link itself, with its keys and name, stays on the device that
//! made it.

use buccanet_protocol::api::AdminAction;
use serde::{Deserialize, Serialize};

use crate::client::Client;
use crate::error::SdkError;
use crate::time::now_iso;

/// A link this device made for a room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteLinkInfo {
    pub invite_id: String,
    pub link: String,
    pub expires_at: String,
}

impl Client {
    /// The links this device made for a room that have not expired, newest first.
    pub async fn invite_links(&self, room_id: &str) -> Result<Vec<InviteLinkInfo>, SdkError> {
        let mut inner = self.inner.lock().await;
        let now = now_iso();
        let room = inner.room_mut(room_id)?;
        room.invite_links.retain(|link| link.expires_at > now);
        let mut links = room.invite_links.clone();
        links.reverse();
        Ok(links)
    }

    /// Revokes a link of the room as its admin: whoever opens it is told it no longer works.
    pub async fn revoke_invite(&self, room_id: &str, invite_id: &str) -> Result<(), SdkError> {
        self.admin_ready(room_id).await?;
        let _: serde_json::Value = self.admin_request(room_id, AdminAction::RevokeInvite { invite_id: invite_id.to_string() }).await?;
        let mut inner = self.inner.lock().await;
        inner.room_mut(room_id)?.invite_links.retain(|link| link.invite_id != invite_id);
        self.persist(&inner);
        Ok(())
    }

    /// Revokes every live link of a room this device gives up, as far as the relay answers.
    pub(crate) async fn revoke_all_invites(&self, room_id: &str) {
        let Ok(links) = self.invite_links(room_id).await else { return };
        for link in links {
            if let Err(error) = self.revoke_invite(room_id, &link.invite_id).await {
                tracing::warn!("revoking a link of room {room_id}: {error}");
            }
        }
    }
}
