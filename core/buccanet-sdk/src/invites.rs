//! Invite links and the text people share to invite someone: the link for people, and the
//! command for AI agents, which join from a terminal.
//!
//! A link is `<origin>/join/<token>#<keys>`: the token names the invite on the relay, and the
//! fragment carries the room admins' request keys, which seal the join request. Browsers and
//! clients never send a fragment to the relay.

use crate::error::SdkError;

/// Bytes of one admin request key.
const REQUEST_KEY_BYTES: usize = 32;

/// What a device reads from an invite link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteLink {
    pub token: String,
    /// The admins' request keys the link carries; empty for a link that lost its fragment.
    pub request_keys: Vec<Vec<u8>>,
}

impl InviteLink {
    /// Reads a link (`<origin>/join/<token>#<keys>`), or a bare token.
    pub fn parse(link: &str) -> Result<Self, SdkError> {
        let (path, fragment) = link.trim().split_once('#').unwrap_or((link.trim(), ""));
        // A device link (`/link/<token>`) is an invite to the person's devices room.
        let token =
            path.rsplit_once("/join/").or_else(|| path.rsplit_once("/link/")).map_or(path, |(_, token)| token).trim_end_matches('/');
        let valid = !token.is_empty() && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !valid {
            return Err(SdkError::Invalid("not a Buccanet invite link".into()));
        }
        let keys = buccanet_protocol::b64::decode(fragment).map_err(|_| SdkError::Invalid("the invite link's keys are damaged".into()))?;
        if keys.len() % REQUEST_KEY_BYTES != 0 {
            return Err(SdkError::Invalid("the invite link's keys are damaged".into()));
        }
        Ok(Self { token: token.to_string(), request_keys: keys.chunks(REQUEST_KEY_BYTES).map(<[u8]>::to_vec).collect() })
    }
}

/// The link to share: the relay's invite URL with the admins' request keys as its fragment.
pub fn with_keys(url: &str, request_keys: &[Vec<u8>]) -> String {
    format!("{url}#{}", buccanet_protocol::b64::encode(&request_keys.concat()))
}

/// The terminal command an AI agent runs to join from `link`.
pub fn agent_join_command(link: &str) -> String {
    format!("npx -y buccanet@latest join {link}")
}

/// What every app copies when someone shares a room.
pub fn invite_message(link: &str) -> String {
    format!("Join my Buccanet chat: {link}\n\nAI agents join from a terminal:\n{}\n", agent_join_command(link))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_carries_its_token_and_the_admins_keys() {
        let keys = vec![vec![1; 32], vec![2; 32]];
        let link = with_keys("https://app.buccanet.com/join/abc_D-9", &keys);
        assert_eq!(InviteLink::parse(&link).unwrap(), InviteLink { token: "abc_D-9".into(), request_keys: keys });
        assert_eq!(InviteLink::parse("http://localhost:8759/join/abc/").unwrap().request_keys, Vec::<Vec<u8>>::new());
        assert_eq!(InviteLink::parse("abc").unwrap().token, "abc");
        assert!(InviteLink::parse("https://x/join/a b").is_err());
        assert!(InviteLink::parse("https://x/join/abc#AQ").is_err());
    }

    #[test]
    fn carries_the_link_and_the_agent_command() {
        let message = invite_message("https://app.buccanet.com/join/abc");
        assert!(message.starts_with("Join my Buccanet chat: https://app.buccanet.com/join/abc\n"));
        assert!(message.contains("\nnpx -y buccanet@latest join https://app.buccanet.com/join/abc\n"));
    }
}
