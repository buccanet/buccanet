//! Reports of objectionable content or behaviour, sent by a device to its relay's operator. The
//! relay reads no message, so a report carries only what the reporter chooses to disclose: who is
//! reported, a reason from a fixed list, optional words of its own, and optionally the plaintext
//! of messages it selects. `docs/PRIVACY.md` says what a report reveals.

use serde::{Deserialize, Serialize};

use crate::api::DeviceKind;
use crate::envelope::TEXT_MAX_CHARS;
use crate::person::PERSON_NAME_MAX_CHARS;

/// Characters of the reporter's own words.
pub const REPORT_DETAILS_MAX_CHARS: usize = 2_000;
/// Messages one report quotes at most.
pub const REPORT_MESSAGES_MAX: usize = 20;
/// Device ids of the reported person one report lists at most, as many as a roster holds links.
pub const REPORT_DEVICES_MAX: usize = crate::person::ROSTER_LINKS_MAX;
/// The largest report a relay takes, as JSON.
pub const REPORT_MAX_BYTES: usize = 128 * 1024;
/// Days a relay keeps a report.
pub const REPORT_DAYS: u64 = 180;
/// Longest id a report names: room, person and device ids are far shorter.
const ID_MAX_CHARS: usize = 100;

/// Why a person is reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReportReason {
    Spam,
    Harassment,
    SexualContent,
    Violence,
    IllegalContent,
    Other,
}

impl ReportReason {
    pub const ALL: [ReportReason; 6] = [
        ReportReason::Spam,
        ReportReason::Harassment,
        ReportReason::SexualContent,
        ReportReason::Violence,
        ReportReason::IllegalContent,
        ReportReason::Other,
    ];

    /// The words an operator reads.
    pub fn label(self) -> &'static str {
        match self {
            ReportReason::Spam => "spam",
            ReportReason::Harassment => "harassment",
            ReportReason::SexualContent => "sexual content",
            ReportReason::Violence => "violence",
            ReportReason::IllegalContent => "illegal content",
            ReportReason::Other => "other",
        }
    }
}

/// The person reported, as the reporter's device knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportedPerson {
    /// Absent when the reporter met a device whose person card it never received.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub person_id: Option<String>,
    pub name: String,
    pub kind: DeviceKind,
    pub device_ids: Vec<String>,
}

/// A message the reporter selected, decrypted on its device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportedMessage {
    pub device_id: String,
    pub author: String,
    /// When it was sent, RFC 3339.
    pub at: String,
    pub text: String,
}

/// `POST /reports`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReport {
    /// The room the reported messages or behaviour belong to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    pub reported: ReportedPerson,
    pub reason: ReportReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default)]
    pub messages: Vec<ReportedMessage>,
}

/// The answer to `POST /reports`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportFiled {
    pub report_id: String,
}

fn within(text: &str, max: usize, what: &str) -> Result<(), String> {
    match text.chars().count() {
        0 => Err(format!("{what} is empty")),
        count if count > max => Err(format!("{what} is longer than {max} characters")),
        _ => Ok(()),
    }
}

fn id(text: &str, what: &str) -> Result<(), String> {
    within(text, ID_MAX_CHARS, what)
}

impl ReportedPerson {
    fn check(&self) -> Result<(), String> {
        if let Some(person_id) = &self.person_id {
            id(person_id, "the person id")?;
        }
        within(self.name.trim(), PERSON_NAME_MAX_CHARS, "the reported name")?;
        if self.device_ids.is_empty() || self.device_ids.len() > REPORT_DEVICES_MAX {
            return Err(format!("a report names 1 to {REPORT_DEVICES_MAX} devices of the person"));
        }
        self.device_ids.iter().try_for_each(|device_id| id(device_id, "a device id"))
    }
}

impl ReportedMessage {
    fn check(&self) -> Result<(), String> {
        id(&self.device_id, "a message's device id")?;
        within(&self.author, PERSON_NAME_MAX_CHARS, "a message's author")?;
        within(&self.at, 40, "a message's time")?;
        within(&self.text, TEXT_MAX_CHARS, "a message's text")
    }
}

impl FileReport {
    /// Whether the report fits the limits a relay holds it to; the reason says what does not.
    pub fn check(&self) -> Result<(), String> {
        if let Some(room_id) = &self.room_id {
            id(room_id, "the room id")?;
        }
        self.reported.check()?;
        if let Some(details) = &self.details {
            within(details.trim(), REPORT_DETAILS_MAX_CHARS, "the details")?;
        }
        if self.messages.len() > REPORT_MESSAGES_MAX {
            return Err(format!("a report quotes {REPORT_MESSAGES_MAX} messages at most"));
        }
        if !self.messages.is_empty() && self.room_id.is_none() {
            return Err("quoted messages need the room they come from".into());
        }
        self.messages.iter().try_for_each(ReportedMessage::check)?;
        let size = serde_json::to_vec(self).map_err(|error| error.to_string())?.len();
        match size > REPORT_MAX_BYTES {
            true => Err(format!("a report holds {REPORT_MAX_BYTES} bytes at most")),
            false => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> FileReport {
        FileReport {
            room_id: Some("room".into()),
            reported: ReportedPerson {
                person_id: Some("person".into()),
                name: "Eve".into(),
                kind: DeviceKind::Human,
                device_ids: vec!["device".into()],
            },
            reason: ReportReason::Harassment,
            details: Some("she keeps writing".into()),
            messages: vec![ReportedMessage {
                device_id: "device".into(),
                author: "Eve".into(),
                at: "2026-12-06T10:00:00Z".into(),
                text: "hello".into(),
            }],
        }
    }

    #[test]
    fn a_report_within_its_limits_checks_out_and_keeps_its_shape() {
        let report = report();
        assert_eq!(report.check(), Ok(()));
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["reason"], "harassment");
        assert_eq!(json["reported"]["deviceIds"][0], "device");
        assert_eq!(serde_json::to_value(ReportReason::SexualContent).unwrap(), "sexualContent");
    }

    #[test]
    fn a_report_past_its_limits_is_refused() {
        let mut quoted_alone = report();
        quoted_alone.room_id = None;
        assert!(quoted_alone.check().is_err(), "messages need their room");

        let mut nobody = report();
        nobody.reported.device_ids.clear();
        assert!(nobody.check().is_err());

        let mut long = report();
        long.details = Some("x".repeat(REPORT_DETAILS_MAX_CHARS + 1));
        assert!(long.check().is_err());

        let mut many = report();
        many.messages = vec![many.messages[0].clone(); REPORT_MESSAGES_MAX + 1];
        assert!(many.check().is_err());

        let mut heavy = report();
        heavy.messages = vec![ReportedMessage { text: "x".repeat(TEXT_MAX_CHARS), ..heavy.messages[0].clone() }; 10];
        assert!(heavy.check().unwrap_err().contains("bytes"));
    }
}
