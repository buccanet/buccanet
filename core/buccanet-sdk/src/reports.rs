//! Reporting a person to the relay's operator (`buccanet_protocol::report`). The app names who is
//! reported and which messages to quote; this device fills in what it knows of that person and
//! the plaintext of the messages, since the relay can read none of it. Blocking the person as
//! well is the app's call to `block`.

use std::collections::BTreeSet;

use buccanet_protocol::person::{PersonCard, verify_chain};
use buccanet_protocol::report::{FileReport, ReportReason, ReportedMessage, ReportedPerson};
use serde::{Deserialize, Serialize};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::MemberInfo;

/// A report as an app fills it in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// The room the report is about; quoting messages needs it.
    #[serde(default)]
    pub room_id: Option<String>,
    /// Who is reported: a person id, or the device id of a member of `room_id`.
    pub subject: String,
    pub reason: ReportReason,
    /// The reporter's own words.
    #[serde(default)]
    pub details: Option<String>,
    /// The seqs of the messages of `room_id` to quote, as this device decrypted them.
    #[serde(default)]
    pub message_seqs: Vec<u64>,
}

fn invalid(message: impl Into<String>) -> SdkError {
    SdkError::Invalid(message.into())
}

/// The reported person as its card describes it.
fn person_of_card(card: &PersonCard) -> ReportedPerson {
    let device_ids = verify_chain(&card.chain).map(|roster| roster.devices.into_iter().map(|device| device.device_id).collect());
    ReportedPerson {
        person_id: Some(card.about.person_id.clone()),
        name: card.about.name.clone(),
        kind: card.about.kind,
        device_ids: device_ids.unwrap_or_default(),
    }
}

/// A member whose person card this device never received: the member's device alone.
fn person_of_member(member: &MemberInfo) -> ReportedPerson {
    ReportedPerson {
        person_id: member.person_id.clone(),
        name: member.name.clone(),
        kind: member.kind,
        device_ids: vec![member.device_id.clone()],
    }
}

impl Inner {
    /// Who `subject` names: a person whose card this device holds, or a member of the room.
    fn reported(&self, room_id: Option<&str>, subject: &str) -> Result<ReportedPerson, SdkError> {
        if subject == self.state.identity.device_id || Some(subject) == self.own_person_id().as_deref() {
            return Err(invalid("a person cannot report itself"));
        }
        if let Ok(card) = self.card_for(subject) {
            return Ok(person_of_card(&card));
        }
        let member = match room_id {
            Some(room_id) => self.room(room_id)?.member(subject),
            None => None,
        };
        let member = member.ok_or_else(|| invalid(format!("this device knows no person or member {subject}")))?;
        let card = member.person_id.as_deref().and_then(|person_id| self.card_for(person_id).ok());
        Ok(card.as_ref().map_or_else(|| person_of_member(member), person_of_card))
    }

    /// The messages of a room with the seqs asked, in the room's order.
    fn quoted(&self, room_id: Option<&str>, seqs: &[u64]) -> Result<Vec<ReportedMessage>, SdkError> {
        let seqs: BTreeSet<u64> = seqs.iter().copied().collect();
        if seqs.is_empty() {
            return Ok(Vec::new());
        }
        let room = self.room(room_id.ok_or_else(|| invalid("quoting messages needs their room"))?)?;
        let found: Vec<ReportedMessage> = room
            .messages
            .iter()
            .filter(|message| seqs.contains(&message.seq) && !message.unreadable && message.system.is_none())
            .map(|message| ReportedMessage {
                device_id: message.sender_device_id.clone(),
                author: message.author_name.clone(),
                at: message.at.clone(),
                text: message.text.clone(),
            })
            .collect();
        match found.len() == seqs.len() {
            true => Ok(found),
            false => Err(invalid("some of these messages are not in the room on this device, or could not be read")),
        }
    }

    fn file_report(&self, report: &Report) -> Result<FileReport, SdkError> {
        let room_id = report.room_id.as_deref();
        let details = report.details.as_deref().map(str::trim).filter(|details| !details.is_empty()).map(str::to_string);
        let filed = FileReport {
            room_id: report.room_id.clone(),
            reported: self.reported(room_id, &report.subject)?,
            reason: report.reason,
            details,
            messages: self.quoted(room_id, &report.message_seqs)?,
        };
        filed.check().map_err(invalid)?;
        Ok(filed)
    }
}

impl Client {
    /// Reports a person to the relay's operator, with the messages chosen. Returns the report's id.
    /// The relay learns the room, the person and the plaintext of the quoted messages.
    pub async fn report(&self, report: Report) -> Result<String, SdkError> {
        let filed = self.inner.lock().await.file_report(&report)?;
        Ok(self.relay.file_report(&filed).await?.report_id)
    }
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::DeviceKind;

    use super::*;
    use crate::events::ChatMessage;

    fn message(seq: u64, text: &str) -> ChatMessage {
        ChatMessage {
            room_id: "r".into(),
            id: String::new(),
            seq,
            sender_device_id: "eve-phone".into(),
            author_name: "Eve".into(),
            author_kind: DeviceKind::Human,
            text: text.into(),
            at: "2026-12-06T10:00:00.000Z".into(),
            own: false,
            shared: false,
            mentions: Vec::new(),
            unreadable: false,
            ..ChatMessage::default()
        }
    }

    /// Ada's device in a room with Eve's phone, whose card it never received.
    fn ada() -> Inner {
        let mut inner = crate::commits::tests::device("ada");
        let mut room = crate::room_state::tests::room();
        let eve = MemberInfo {
            device_id: "eve-phone".into(),
            name: "Eve".into(),
            kind: DeviceKind::Human,
            admin: false,
            person_id: None,
            photo: None,
            silenced: false,
            own: false,
            verified: false,
            invitable: false,
        };
        room.members = vec![eve];
        room.messages = vec![message(3, "first"), message(4, "second"), ChatMessage { unreadable: true, ..message(5, "") }];
        inner.state.rooms.insert(room.room_id.clone(), room);
        inner
    }

    fn report(subject: &str, seqs: Vec<u64>) -> Report {
        Report {
            room_id: Some("r".into()),
            subject: subject.into(),
            reason: ReportReason::Spam,
            details: Some("  ".into()),
            message_seqs: seqs,
        }
    }

    #[test]
    fn a_report_names_the_member_and_quotes_the_messages_chosen() {
        let filed = ada().file_report(&report("eve-phone", vec![4])).unwrap();
        assert_eq!(filed.reported.device_ids, ["eve-phone"]);
        assert_eq!((filed.reported.name.as_str(), filed.reported.person_id.as_ref()), ("Eve", None));
        assert_eq!(filed.messages.iter().map(|message| message.text.as_str()).collect::<Vec<_>>(), ["second"]);
        assert_eq!(filed.details, None, "blank words are no details");
    }

    #[test]
    fn a_report_refuses_the_reporter_strangers_and_messages_it_cannot_quote() {
        let inner = ada();
        assert!(inner.file_report(&report("ada", Vec::new())).is_err(), "nobody reports itself");
        assert!(inner.file_report(&report("mallory", Vec::new())).is_err());
        assert!(inner.file_report(&report("eve-phone", vec![9])).is_err(), "a message this device does not hold");
        assert!(inner.file_report(&report("eve-phone", vec![5])).is_err(), "a message it could not read");
        let roomless = Report { room_id: None, ..report("eve-phone", Vec::new()) };
        assert!(inner.file_report(&roomless).is_err(), "a member is found through its room");
    }
}
