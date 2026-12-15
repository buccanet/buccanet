use buccanet_protocol::api::codes;

/// The code of an error raised on this side: the relay could not be reached.
pub const NETWORK_CODE: &str = "network";
/// The code of an answer from something in front of the relay, such as a proxy or a firewall.
pub const RELAY_UNAVAILABLE_CODE: &str = "relay_unavailable";
/// The code of a join this device asked for a room it is already in: the app opens the room.
pub const ALREADY_MEMBER_CODE: &str = "already_member";
/// This device was made admin a moment ago; its role is being confirmed. Try again shortly.
pub const ADMIN_PENDING_CODE: &str = "admin_pending";
/// An attachment is larger than a message carries.
pub const ATTACHMENT_TOO_LARGE_CODE: &str = "attachment_too_large";
/// The only admin of a room asked to leave it.
pub const LAST_ADMIN_CODE: &str = "last_admin";
/// The member named to take the admin role over cannot yet: this device holds no card of their
/// person to seal the admin key to. Apps let the person pick another member.
pub const SUCCESSOR_NOT_READY_CODE: &str = "successor_not_ready";

#[derive(Debug, thiserror::Error)]
pub enum SdkError {
    #[error("relay answered {status} {code}: {message}")]
    Relay { status: u16, code: String, message: String },
    /// An answer without the relay's error body: a proxy or firewall in front of the relay
    /// refused the request, and the relay never saw it.
    #[error("{}", edge_refusal(*status))]
    Edge { status: u16 },
    #[error("the relay could not be reached: {0}")]
    Network(String),
    #[error("MLS failure: {0}")]
    Mls(String),
    #[error("unknown room {0}")]
    UnknownRoom(String),
    /// This device asked to join a room it is already in.
    #[error("this device is already in room {0}")]
    AlreadyMember(String),
    #[error("invalid input: {0}")]
    Invalid(String),
    /// This device was made admin a moment ago, and another admin's device has not confirmed its
    /// admin key with the relay yet; apps say the role is being set up and to try again shortly.
    #[error("this device's admin role waits for another admin's device to confirm it")]
    AdminPending,
    /// The person is the only admin of the room it wants to leave; apps offer to make another
    /// member admin first.
    #[error("you are the only admin of this room: make another member admin before leaving")]
    LastAdmin,
    /// The member named to take the admin role over cannot yet: this device holds no card of
    /// their person. Apps let the person pick another member.
    #[error("{0} cannot take the admin role over yet")]
    SuccessorNotReady(String),
    /// An attachment is empty or larger than `max_bytes`; apps check the size first with
    /// `attachment_max_bytes` and say so before preparing it.
    #[error("an attachment holds 1 byte to {} MB", max_bytes / 1024 / 1024)]
    AttachmentTooLarge { max_bytes: u64 },
    #[error("stored state is unreadable: {0}")]
    State(String),
    /// The relay's pace for this device was reached here; the next minute or day opens again.
    #[error("{0}")]
    Paced(String),
    /// The agents of a room sent as many messages in a row as the room allows.
    #[error("the agents reached this room's limit of messages in a row: a person has to write first")]
    AgentBurst,
    /// An agent's message holds something shaped like a key, by the gitleaks rule named.
    #[error("an agent cannot send what looks like a secret ({0}); secrets never go into a room")]
    SecretShaped(String),
}

fn edge_refusal(status: u16) -> String {
    match status {
        403 => "a proxy or firewall in front of the relay refused this address (403)".into(),
        _ => format!("a proxy in front of the relay answered {status} for it"),
    }
}

impl SdkError {
    pub fn is_stale_epoch(&self) -> bool {
        self.relay_code() == Some(codes::STALE_EPOCH)
    }

    /// The relay refused a credential from another day: take today's and send again.
    pub fn is_credential_expired(&self) -> bool {
        self.relay_code() == Some(codes::CREDENTIAL_EXPIRED)
    }

    /// The stable code of a relay refusal, such as `room_full` or `rate_limited`.
    pub fn relay_code(&self) -> Option<&str> {
        match self {
            SdkError::Relay { code, .. } => Some(code),
            _ => None,
        }
    }

    /// A stable code an app can turn into its own words: the relay's code when it refused,
    /// `network` when it could not be reached, `relay_unavailable` when something in front of it
    /// answered instead, `already_member` when this device asked to join a room it is in.
    pub fn code(&self) -> Option<&str> {
        match self {
            SdkError::Network(_) => Some(NETWORK_CODE),
            SdkError::Edge { .. } => Some(RELAY_UNAVAILABLE_CODE),
            SdkError::AlreadyMember(_) => Some(ALREADY_MEMBER_CODE),
            SdkError::AdminPending => Some(ADMIN_PENDING_CODE),
            SdkError::AttachmentTooLarge { .. } => Some(ATTACHMENT_TOO_LARGE_CODE),
            SdkError::LastAdmin => Some(LAST_ADMIN_CODE),
            SdkError::SuccessorNotReady(_) => Some(SUCCESSOR_NOT_READY_CODE),
            _ => self.relay_code(),
        }
    }

    pub fn mls(error: impl std::fmt::Debug) -> Self {
        SdkError::Mls(format!("{error:?}"))
    }
}

impl From<reqwest::Error> for SdkError {
    fn from(error: reqwest::Error) -> Self {
        SdkError::Network(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_an_app_words_carries_a_stable_code() {
        let refused = SdkError::Relay { status: 404, code: "device_unknown".into(), message: "gone".into() };
        assert_eq!(refused.code(), Some("device_unknown"));
        assert_eq!(SdkError::Network("dns".into()).code(), Some(NETWORK_CODE));
        assert_eq!(SdkError::Edge { status: 502 }.code(), Some(RELAY_UNAVAILABLE_CODE));
        assert_eq!(SdkError::AlreadyMember("room".into()).code(), Some(ALREADY_MEMBER_CODE));
        assert_eq!(SdkError::Invalid("x".into()).code(), None);
    }
}
