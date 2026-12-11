//! Push tokens and notification choices as foreign languages see them.

use buccanet_sdk as sdk;

use crate::types::ChatMessage;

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
}

impl From<sdk::NotificationLevel> for NotificationLevel {
    fn from(level: sdk::NotificationLevel) -> Self {
        match level {
            sdk::NotificationLevel::Every => NotificationLevel::Every,
            sdk::NotificationLevel::TenMinutes => NotificationLevel::TenMinutes,
            sdk::NotificationLevel::Hourly => NotificationLevel::Hourly,
            sdk::NotificationLevel::Off => NotificationLevel::Off,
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
        }
    }
}

/// A message an app hands back to ask whether it notifies.
impl From<ChatMessage> for sdk::ChatMessage {
    fn from(m: ChatMessage) -> Self {
        Self {
            room_id: m.room_id,
            id: m.id,
            seq: m.seq,
            sender_device_id: m.sender_device_id,
            author_name: m.author_name,
            author_kind: m.author_kind.into(),
            text: m.text,
            at: m.at,
            own: m.own,
            shared: m.shared,
            mentions: m.mentions,
            unreadable: m.unreadable,
            delivery: m.delivery.map(Into::into),
            failure: m.failure,
        }
    }
}
