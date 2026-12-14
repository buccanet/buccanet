//! Joining rooms as foreign languages see it: invite links, their preview, this device's own
//! waiting requests, and the requests a room's admins decide.

use crate::types::{JoinPending, PendingJoin};
use crate::{BuccanetClient, BuccanetError};

/// A room as a person sees it from an invite link, before joining.
#[derive(Debug, Clone, uniffi::Record)]
pub struct RoomPreview {
    pub room_id: String,
    pub title: Option<String>,
    pub member_count: u32,
    pub approval: bool,
    pub expires_at: String,
    /// This device is in the room already: offer to open it instead of joining.
    pub joined: bool,
}

#[uniffi::export(async_runtime = "tokio")]
impl BuccanetClient {
    pub async fn create_invite(&self, room_id: String) -> Result<String, BuccanetError> {
        Ok(self.client.create_invite(&room_id).await?)
    }

    /// What a person sees before joining from a link: the room's name, member count, whether an
    /// admin decides, and until when it works. An expired or revoked link fails with the code
    /// `invite_expired`.
    pub async fn preview_invite(&self, link: String) -> Result<RoomPreview, BuccanetError> {
        let p = self.client.preview_invite(&link).await?;
        Ok(RoomPreview {
            room_id: p.room_id,
            title: p.title,
            member_count: p.member_count,
            approval: p.approval,
            expires_at: p.expires_at,
            joined: p.joined,
        })
    }

    /// The join requests this device sent that still wait for an admin.
    pub async fn waiting_joins(&self) -> Vec<JoinPending> {
        self.client.waiting_joins().await.into_iter().map(Into::into).collect()
    }

    pub async fn join(&self, link: String) -> Result<JoinPending, BuccanetError> {
        let pending = self.client.join(&link).await?;
        Ok(pending.into())
    }

    pub async fn pending_requests(&self, room_id: String) -> Result<Vec<PendingJoin>, BuccanetError> {
        Ok(self.client.pending_requests(&room_id).await?.into_iter().map(Into::into).collect())
    }

    pub async fn approve(&self, room_id: String, request_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.approve(&room_id, &request_id).await?)
    }

    pub async fn reject(&self, room_id: String, request_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.reject(&room_id, &request_id).await?)
    }
}
