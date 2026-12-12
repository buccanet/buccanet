//! Push tokens and notification choices as foreign languages see them.

use buccanet_sdk as sdk;

use crate::{BuccanetClient, BuccanetError};

/// The push service an app received its token from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Platform {
    /// Firebase Cloud Messaging, on Android.
    Fcm,
    /// Apple Push Notification service, for store builds.
    Apns,
    /// Apple Push Notification service, for development builds.
    ApnsSandbox,
}

impl From<Platform> for sdk::Platform {
    fn from(platform: Platform) -> Self {
        match platform {
            Platform::Fcm => sdk::Platform::Fcm,
            Platform::Apns => sdk::Platform::Apns,
            Platform::ApnsSandbox => sdk::Platform::ApnsSandbox,
        }
    }
}

/// How often a room wakes this device and notifies the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NotificationLevel {
    Every,
    TenMinutes,
    Hourly,
    Off,
    /// Only messages that name the person, name everyone or answer it.
    Mentions,
}

impl From<sdk::NotificationLevel> for NotificationLevel {
    fn from(level: sdk::NotificationLevel) -> Self {
        match level {
            sdk::NotificationLevel::Every => NotificationLevel::Every,
            sdk::NotificationLevel::TenMinutes => NotificationLevel::TenMinutes,
            sdk::NotificationLevel::Hourly => NotificationLevel::Hourly,
            sdk::NotificationLevel::Off => NotificationLevel::Off,
            sdk::NotificationLevel::Mentions => NotificationLevel::Mentions,
        }
    }
}

impl From<NotificationLevel> for sdk::NotificationLevel {
    fn from(level: NotificationLevel) -> Self {
        match level {
            NotificationLevel::Every => sdk::NotificationLevel::Every,
            NotificationLevel::TenMinutes => sdk::NotificationLevel::TenMinutes,
            NotificationLevel::Hourly => sdk::NotificationLevel::Hourly,
            NotificationLevel::Off => sdk::NotificationLevel::Off,
            NotificationLevel::Mentions => sdk::NotificationLevel::Mentions,
        }
    }
}

/// How rooms without a setting of their own notify, direct chats and groups apart, and whether
/// reactions to the person's messages do.
#[derive(Debug, Clone, Copy, uniffi::Record)]
pub struct NotificationDefaults {
    pub direct: NotificationLevel,
    pub groups: NotificationLevel,
    pub reactions: bool,
}

impl From<sdk::NotificationDefaults> for NotificationDefaults {
    fn from(d: sdk::NotificationDefaults) -> Self {
        Self { direct: d.direct.into(), groups: d.groups.into(), reactions: d.reactions }
    }
}

impl From<NotificationDefaults> for sdk::NotificationDefaults {
    fn from(d: NotificationDefaults) -> Self {
        Self { direct: d.direct.into(), groups: d.groups.into(), reactions: d.reactions }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl BuccanetClient {
    pub async fn notification_defaults(&self) -> NotificationDefaults {
        self.client.notification_defaults().await.into()
    }

    /// Sets how direct chats and groups notify unless a room has its own setting, and reactions.
    pub async fn set_notification_defaults(&self, defaults: NotificationDefaults) -> Result<(), BuccanetError> {
        Ok(self.client.set_notification_defaults(defaults.into()).await?)
    }

    /// Gives a room back to the setting of its category.
    pub async fn reset_room_notifications(&self, room_id: String) -> Result<(), BuccanetError> {
        Ok(self.client.reset_room_notifications(&room_id).await?)
    }
}
