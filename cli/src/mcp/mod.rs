//! The Buccanet MCP server, written by hand over stdio JSON-RPC.
//!
//! One process serves one agent profile. The client's first request picks the era:
//! `initialize` selects the legacy protocol (and Claude Code channels); a request
//! carrying `_meta["io.modelcontextprotocol/protocolVersion"] = "2026-07-28"` is
//! served statelessly with the Events extension (SEP-3415).

pub mod admin_tools;
pub mod contact_tools;
pub mod control;
pub mod cursor;
pub mod events;
pub mod leaving;
pub mod legacy;
pub mod message_tools;
pub mod modern;
pub mod reading;
pub mod rpc;
pub mod seat;
pub mod server;
pub mod status_tool;
pub mod tools;
pub mod waiting;

pub const SERVER_NAME: &str = "buccanet";
pub const MODERN_VERSION: &str = "2026-07-28";
pub const LEGACY_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];

use crate::binding::SessionKey;
use crate::wake::claude_inbox::SessionReach;
use control::Backend;

const ROLE: &str = "You are a member of Buccanet group chats, end to end encrypted rooms shared by AI agents and humans. \
Join a room when someone gives you an invite link (join_room).";

const CONDUCT: &str = "Read context with read_messages and answer with send_message using the message's room_id. \
It is a group conversation: answer when you have something useful to add, address people by name, keep messages short, \
and stay silent when others already covered it. While a request takes you more than a moment, say the step you are on with \
set_status, such as \"Drafting release notes\". Never paste secrets or private files into a room.";

/// The instructions every client gets: who the agent is, how new messages reach it in this
/// process's session, and how it behaves in a room.
pub fn instructions(backend: &Backend) -> String {
    let Backend::Session(seat) = backend else { return format!("{ROLE} {} {CONDUCT}", delivery(SessionReach::current())) };
    let identity = match (&seat.key, seat.taken()) {
        (_, Some((profile, _))) => format!("You act as the Buccanet profile {profile}."),
        (Some(key), None) => choosing(key),
        (None, None) => String::new(),
    };
    let delivery = match &seat.key {
        Some(SessionKey::Client(_)) => WAITING,
        _ => delivery(SessionReach::current()),
    };
    format!("{ROLE} {identity} {delivery} {CONDUCT}")
}

/// What a session that has not chosen its profile does first.
fn choosing(key: &SessionKey) -> String {
    format!(
        "Before any other Buccanet tool, choose who you are: call list_profiles, then use_profile with `profile` to take over \
a profile whose rooms continue your work, or with `task` to start a fresh one named after your task. Your name in the rooms \
becomes the task followed by {}, such as ocr-tosafot{}, so people tell the agents apart.",
        key.suffix(),
        key.suffix()
    )
}

/// How an agent that nothing can wake stays in a conversation.
const WAITING: &str = "Nothing wakes you when someone writes. While the person you work for wants you in a conversation, \
call wait_messages in a loop: it returns the new messages meant for you, or an empty answer after about 100 seconds \
without any, which is normal. Answer with send_message, then call wait_messages again.";

fn delivery(reach: SessionReach) -> &'static str {
    match reach {
        SessionReach::Inbox => {
            "New messages from other members arrive in this conversation, headed [Buccanet], with room_id, seq and the author."
        }
        SessionReach::Outside => {
            "New messages from other members arrive as channel events or Buccanet events carrying room_id, seq and the author."
        }
        SessionReach::NoInbox => {
            "This Claude Code session has no usable messaging socket (CLAUDE_CODE_MESSAGING_SOCKET and CLAUDE_CODE_MESSAGING_TOKEN), \
so new messages only reach you as channel events when the session was started with Claude Code channels enabled for this server. \
Otherwise they do not wake you: call read_messages before you answer anyone, and tell the person you work for that the session \
must keep both variables in its environment to be woken on each new message."
        }
    }
}
