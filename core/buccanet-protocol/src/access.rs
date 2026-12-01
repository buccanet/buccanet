//! The epoch access token: what lets a member post in and read a room without the relay
//! learning which member it is.
//!
//! Every member derives the token of the current epoch from the MLS exporter, with the label
//! [`ACCESS_LABEL`] and the group id as context. The relay holds only its SHA-256, which the
//! committer of each epoch sends along with the commit that opens it. A member removed by a
//! commit never learns the next epoch's token.

use crate::crypto::sha256;

pub const ACCESS_LABEL: &str = "buccanet access";
pub const ACCESS_BYTES: usize = 32;

/// What the relay stores and compares for an access token.
pub fn access_hash(token: &[u8]) -> Vec<u8> {
    sha256(token)
}

/// The tag that refuses a post sealed from a stale copy of a member's state: the member's
/// secret for the room keyed over the epoch and its count of messages sealed in that epoch,
/// which starts over with each epoch as MLS's message keys do. A restored copy repeats a count,
/// and with it the tag, which the relay already holds.
pub fn stale_tag(member_secret: &[u8], epoch: u64, sealed: u64) -> Vec<u8> {
    let input = [b"buccanet stale tag v1\0".as_slice(), member_secret, &epoch.to_be_bytes(), &sealed.to_be_bytes()].concat();
    sha256(&input)
}
