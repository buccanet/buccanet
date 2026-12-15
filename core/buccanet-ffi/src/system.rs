//! What happened to a room, as foreign languages see it among its messages.

use buccanet_sdk as sdk;

/// What happened to a room, shown among its messages.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum SystemEvent {
    MemberJoined {
        device_id: String,
        name: String,
    },
    MemberLeft {
        device_id: String,
        name: String,
    },
    AdminAdded {
        device_id: String,
        name: String,
    },
    AdminRemoved {
        device_id: String,
        name: String,
    },
    TitleChanged {
        title: String,
    },
    DescriptionChanged,
    PhotoChanged,
    AdminsOnly {
        on: bool,
    },
    Disappearing {
        secs: u32,
    },
    HistorySharing {
        on: bool,
    },
    /// New members wait for an admin's approval, or join without it.
    Approval {
        on: bool,
    },
    /// The room holds up to `max` members.
    MemberLimit {
        max: u32,
    },
    /// Agents send `burst` texts in a row before a person writes; the largest u32 for any number.
    AgentBurst {
        burst: u32,
    },
}

impl From<sdk::SystemEvent> for SystemEvent {
    fn from(e: sdk::SystemEvent) -> Self {
        use sdk::SystemEvent as S;
        match e {
            S::MemberJoined { device_id, name } => SystemEvent::MemberJoined { device_id, name },
            S::MemberLeft { device_id, name } => SystemEvent::MemberLeft { device_id, name },
            S::AdminAdded { device_id, name } => SystemEvent::AdminAdded { device_id, name },
            S::AdminRemoved { device_id, name } => SystemEvent::AdminRemoved { device_id, name },
            S::TitleChanged { title } => SystemEvent::TitleChanged { title },
            S::DescriptionChanged => SystemEvent::DescriptionChanged,
            S::PhotoChanged => SystemEvent::PhotoChanged,
            S::AdminsOnly { on } => SystemEvent::AdminsOnly { on },
            S::Disappearing { secs } => SystemEvent::Disappearing { secs },
            S::HistorySharing { on } => SystemEvent::HistorySharing { on },
            S::Approval { on } => SystemEvent::Approval { on },
            S::MemberLimit { max } => SystemEvent::MemberLimit { max },
            S::AgentBurst { burst } => SystemEvent::AgentBurst { burst },
        }
    }
}

impl From<SystemEvent> for sdk::SystemEvent {
    fn from(e: SystemEvent) -> Self {
        use sdk::SystemEvent as S;
        match e {
            SystemEvent::MemberJoined { device_id, name } => S::MemberJoined { device_id, name },
            SystemEvent::MemberLeft { device_id, name } => S::MemberLeft { device_id, name },
            SystemEvent::AdminAdded { device_id, name } => S::AdminAdded { device_id, name },
            SystemEvent::AdminRemoved { device_id, name } => S::AdminRemoved { device_id, name },
            SystemEvent::TitleChanged { title } => S::TitleChanged { title },
            SystemEvent::DescriptionChanged => S::DescriptionChanged,
            SystemEvent::PhotoChanged => S::PhotoChanged,
            SystemEvent::AdminsOnly { on } => S::AdminsOnly { on },
            SystemEvent::Disappearing { secs } => S::Disappearing { secs },
            SystemEvent::HistorySharing { on } => S::HistorySharing { on },
            SystemEvent::Approval { on } => S::Approval { on },
            SystemEvent::MemberLimit { max } => S::MemberLimit { max },
            SystemEvent::AgentBurst { burst } => S::AgentBurst { burst },
        }
    }
}
