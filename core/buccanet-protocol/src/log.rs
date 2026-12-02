//! A room's ordered log and the records of a live stream.
//!
//! The relay keeps one log per room, in seq order: sealed messages, commits, and the relay's own
//! entries about join requests, none of which names a device. A member reads the entries of an
//! epoch with that epoch's access token; the commit that ends an epoch belongs to it, so a member
//! walks from one epoch to the next, and a member removed by a commit reads its own removal last.

use serde::{Deserialize, Serialize};

use crate::api::RequestStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageKind {
    Commit,
    Application,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub seq: u64,
    /// The epoch the entry belongs to: the epoch it was sealed in, or for a commit, the epoch it
    /// ends.
    pub epoch: u64,
    #[serde(flatten)]
    pub body: LogBody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum LogBody {
    #[serde(rename = "message", rename_all = "camelCase")]
    Message {
        kind: MessageKind,
        #[serde(with = "crate::b64")]
        mls_message: Vec<u8>,
        /// For a commit: the SHA-256 of the next epoch's access token, as its committer sent it.
        /// Members compare it with the token they derive once they merged the commit.
        #[serde(default, skip_serializing_if = "Option::is_none", with = "crate::b64::option")]
        next_access_hash: Option<Vec<u8>>,
    },
    /// A sealed join request arrived; the room admins fetch and open it.
    #[serde(rename = "request.arrived", rename_all = "camelCase")]
    RequestArrived { request_id: String },
    /// An admin approved or rejected a request, so the other admins drop it.
    #[serde(rename = "request.decided", rename_all = "camelCase")]
    RequestDecided { request_id: String, approved: bool },
    /// An entry type this version does not know; clients skip it.
    #[serde(other)]
    Unknown,
}

/// One record of `POST /api/v2/stream`, sent as the `data` of a server sent event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum StreamRecord {
    /// First record: the id that adds subscriptions to this stream.
    #[serde(rename = "opened", rename_all = "camelCase")]
    Opened { stream_id: String },
    #[serde(rename = "entry", rename_all = "camelCase")]
    Entry { room_id: String, entry: LogEntry },
    /// A watched join request was decided.
    #[serde(rename = "request", rename_all = "camelCase")]
    Request { request_id: String, status: RequestStatus },
    /// A sealed signal for the members of a room at an epoch (`signal.rs`), never stored.
    #[serde(rename = "signal", rename_all = "camelCase")]
    Signal {
        room_id: String,
        epoch: u64,
        #[serde(with = "crate::b64")]
        sealed: Vec<u8>,
    },
    /// A letter in a watched mailbox, sealed to its owner.
    #[serde(rename = "letter", rename_all = "camelCase")]
    Letter {
        #[serde(with = "crate::b64")]
        mailbox_id: Vec<u8>,
        letter_id: String,
        #[serde(with = "crate::b64")]
        sealed: Vec<u8>,
    },
    #[serde(other)]
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_round_trip_and_unknown_types_are_skipped() {
        let commit = LogEntry {
            seq: 4,
            epoch: 1,
            body: LogBody::Message { kind: MessageKind::Commit, mls_message: vec![1, 2], next_access_hash: Some(vec![3; 32]) },
        };
        let json = serde_json::to_string(&commit).unwrap();
        assert_eq!(serde_json::from_str::<LogEntry>(&json).unwrap(), commit);
        let future: LogEntry = serde_json::from_str(r#"{"seq":5,"epoch":1,"type":"room.archived"}"#).unwrap();
        assert_eq!(future.body, LogBody::Unknown);
        let record: StreamRecord = serde_json::from_str(r#"{"type":"presence","deviceId":"d"}"#).unwrap();
        assert_eq!(record, StreamRecord::Unknown);
    }
}
