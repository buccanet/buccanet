//! The line above the input: a notice that clears itself after a few seconds, or an error that
//! stays until the connection comes back or something newer replaces it.

use std::time::{Duration, Instant};

/// How long a notice stays on the line.
const NOTICE_FOR: Duration = Duration::from_secs(8);

/// What the line shows when nothing is on it.
pub const HINT: &str = "Type a message, or / for commands.";

#[derive(Default)]
pub struct Status {
    text: String,
    /// When a notice leaves the line; `None` for an error, which stays.
    until: Option<Instant>,
    error: bool,
}

impl Status {
    /// Shows `text` for a few seconds.
    pub fn notice(&mut self, text: impl Into<String>) {
        *self = Status { text: text.into(), until: Some(Instant::now() + NOTICE_FOR), error: false };
    }

    /// Shows `text` until the connection comes back or something newer replaces it.
    pub fn error(&mut self, text: impl Into<String>) {
        *self = Status { text: format!("error: {}", text.into()), until: None, error: true };
    }

    /// The connection came back: the error of its outage leaves the line.
    pub fn recovered(&mut self) {
        if self.error {
            self.notice("Connected to the relay again.");
        }
    }

    /// The text the line shows now; empty once a notice expired.
    pub fn shown(&self) -> &str {
        match self.until {
            Some(until) if Instant::now() >= until => "",
            _ => &self.text,
        }
    }

    /// When the line changes by itself, so the UI draws again at that moment.
    pub fn expires_at(&self) -> Option<Instant> {
        self.until.filter(|until| *until > Instant::now())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notice_leaves_and_an_error_stays_until_the_connection_returns() {
        let mut status = Status::default();
        status.notice("Claude joined.");
        assert_eq!(status.shown(), "Claude joined.");
        status.until = Some(Instant::now());
        assert_eq!(status.shown(), "");
        assert!(status.expires_at().is_none());
        status.error("stream: refused");
        assert_eq!(status.shown(), "error: stream: refused");
        assert!(status.expires_at().is_none());
        status.recovered();
        assert_eq!(status.shown(), "Connected to the relay again.");
        status.recovered();
        assert_eq!(status.shown(), "Connected to the relay again.");
    }
}
