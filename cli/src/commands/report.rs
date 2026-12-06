//! `bucca report`: reports a person to the relay's operator, with messages of a room quoted. The
//! relay cannot read a room, so the report carries what this command names and nothing else.

use buccanet_sdk::{Client, Report, ReportReason};
use clap::{Args, ValueEnum};

use super::CommandResult;
use super::contacts::person_of;
use super::debug::{open, resolve_room};

#[derive(Clone, Copy, ValueEnum)]
pub enum ReasonArg {
    Spam,
    Harassment,
    SexualContent,
    Violence,
    IllegalContent,
    Other,
}

impl From<ReasonArg> for ReportReason {
    fn from(reason: ReasonArg) -> Self {
        match reason {
            ReasonArg::Spam => ReportReason::Spam,
            ReasonArg::Harassment => ReportReason::Harassment,
            ReasonArg::SexualContent => ReportReason::SexualContent,
            ReasonArg::Violence => ReportReason::Violence,
            ReasonArg::IllegalContent => ReportReason::IllegalContent,
            ReasonArg::Other => ReportReason::Other,
        }
    }
}

#[derive(Args)]
pub struct ReportOptions {
    #[arg(long, short)]
    pub profile: String,
    /// The person: a contact's or a member's name, a person id, or a member's device id.
    pub person: String,
    #[arg(long, value_enum)]
    pub reason: ReasonArg,
    /// The room the report is about, by id or a unique prefix; quoting messages needs it.
    #[arg(long)]
    pub room: Option<String>,
    /// Your own words for the operator.
    #[arg(long)]
    pub details: Option<String>,
    /// The seq of a message of the room to quote, as `bucca read` shows it; repeat it for several.
    #[arg(long = "message")]
    pub messages: Vec<u64>,
}

/// The person id `wanted` names, or the device id of a member of the room it names.
async fn subject(client: &Client, room: Option<&str>, wanted: &str) -> Result<String, Box<dyn std::error::Error>> {
    match person_of(client, wanted).await {
        Ok(person) => Ok(person),
        Err(error) => {
            let Some(room) = room else { return Err(error) };
            let members = client.room(room).await?.members;
            let found = members.iter().find(|member| member.device_id.starts_with(wanted) || member.name.eq_ignore_ascii_case(wanted));
            found.map(|member| member.device_id.clone()).ok_or(error)
        }
    }
}

pub async fn report(options: ReportOptions) -> CommandResult {
    let (_profile, client, _events) = open(&options.profile).await?;
    let room_id = match &options.room {
        Some(room) => Some(resolve_room(&client, room).await?),
        None => None,
    };
    let subject = subject(&client, room_id.as_deref(), &options.person).await?;
    let report = Report { room_id, subject, reason: options.reason.into(), details: options.details, message_seqs: options.messages };
    let report_id = client.report(report).await?;
    println!(
        "Report {report_id} is sent to the relay's operator. Block the person too with: bucca contact block -p {} <person>",
        options.profile
    );
    Ok(())
}
