//! Public listings: a room admin lists a room under a slug, and a device that knows the slug
//! asks to join without an invite. Every join still waits for a room admin. A slug belongs to
//! this device's listing key, so the device can move it to a fresh room.

use buccanet_protocol::api::{AdminAction, ListingView, SetListing};
use buccanet_protocol::crypto;
use buccanet_protocol::listing::{check_text, owner_bytes, valid_slug};

use crate::client::{Client, JoinPending};
use crate::error::SdkError;
use crate::events::RoomInfo;
use crate::room_details::SettingsEdit;
use crate::state::KeyPair;

fn checked_slug(slug: &str) -> Result<&str, SdkError> {
    if valid_slug(slug) {
        return Ok(slug);
    }
    Err(SdkError::Invalid(format!("{slug} is not a listing slug: use lowercase letters, digits and hyphens")))
}

fn crypto_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::State(format!("crypto: {error}"))
}

impl Client {
    /// Lists a room this device administers under `slug`, or moves the slug this device holds to
    /// it. A room holds one slug.
    pub async fn set_listing(&self, room_id: &str, slug: &str, title: &str, description: &str) -> Result<RoomInfo, SdkError> {
        check_text(title, description).map_err(SdkError::Invalid)?;
        let slug = checked_slug(slug)?.to_string();
        let (owner_key, owner_signature) = {
            let mut inner = self.inner.lock().await;
            if !inner.room(room_id)?.admin {
                return Err(SdkError::Invalid("only a room admin can list it".into()));
            }
            let key = match inner.state.listing_keys.get(&slug) {
                Some(key) => key.clone(),
                None => {
                    let key = match inner.state.listing_key.take() {
                        Some(earlier) => earlier,
                        None => {
                            let (private, public) = crypto::new_signing_key().map_err(crypto_error)?;
                            KeyPair { private, public }
                        }
                    };
                    inner.state.listing_keys.insert(slug.clone(), key.clone());
                    self.persist(&inner);
                    key
                }
            };
            (key.public.clone(), crypto::sign(&key.private, &owner_bytes(&slug, room_id)).map_err(crypto_error)?)
        };
        let body =
            SetListing { slug, title: title.trim().to_string(), description: description.trim().to_string(), owner_key, owner_signature };
        let _: ListingView = self.admin_request(room_id, AdminAction::SetListing(body)).await?;
        self.commit_settings(room_id, SettingsEdit { listed: Some(true), ..SettingsEdit::default() }).await?;
        self.refresh_room(room_id).await
    }

    /// Takes a room this device administers out of the public listings.
    pub async fn unlist(&self, room_id: &str) -> Result<RoomInfo, SdkError> {
        let _: serde_json::Value = self.admin_request(room_id, AdminAction::Unlist).await?;
        self.commit_settings(room_id, SettingsEdit { listed: Some(false), ..SettingsEdit::default() }).await?;
        self.refresh_room(room_id).await
    }

    /// What the relay shows of a listed room.
    pub async fn listing(&self, slug: &str) -> Result<ListingView, SdkError> {
        self.relay.listing(checked_slug(slug)?).await
    }

    /// Asks to join the room listed under `slug`; the Welcome arrives once a room admin approves.
    pub async fn join_listing(&self, slug: &str) -> Result<JoinPending, SdkError> {
        let slug = checked_slug(slug)?.to_string();
        let view = self.relay.listing(&slug).await?;
        self.request_join(&view.room_id, &view.request_keys, |body| async move { self.relay.request_listing_join(&slug, &body).await })
            .await
    }
}
