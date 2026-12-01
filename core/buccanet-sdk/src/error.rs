use buccanet_protocol::api::codes;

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
    #[error("invalid input: {0}")]
    Invalid(String),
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

    pub fn mls(error: impl std::fmt::Debug) -> Self {
        SdkError::Mls(format!("{error:?}"))
    }
}

impl From<reqwest::Error> for SdkError {
    fn from(error: reqwest::Error) -> Self {
        SdkError::Network(error.to_string())
    }
}
