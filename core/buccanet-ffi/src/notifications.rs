//! Push tokens and notification choices as foreign languages see them.

use buccanet_sdk as sdk;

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
