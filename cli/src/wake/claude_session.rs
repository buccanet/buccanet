//! A Claude Code session that joins from inside the chat. The agent runs `bucca join <link>`;
//! that starts this process, tied to the session: it owns the session's agent profile, answers
//! the agent's `bucca send` and `bucca read` on the control socket, and writes new room
//! messages into the session inbox so Claude wakes on its own.

use std::sync::Arc;

use super::attachments::Landings;
use super::briefing::Briefer;
use super::claude_inbox::ClaudeInbox;
use super::{command_prompt, follow, next_batch};
use crate::commands::CommandResult;
use crate::host::open_client;
use crate::mcp::control;
use crate::mcp::tools::ToolContext;
use crate::profile::Profile;

pub struct ClaudeSession {
    pub id: String,
    pub inbox: ClaudeInbox,
}

impl ClaudeSession {
    /// The Claude Code session this process runs in, if any.
    pub fn from_env() -> Option<Self> {
        let id = std::env::var("CLAUDE_CODE_SESSION_ID").ok().filter(|id| !id.is_empty())?;
        Some(Self { id, inbox: ClaudeInbox::from_env()? })
    }
}

/// Runs until the session is gone: a refused delivery means nobody is left to wake.
pub async fn serve(profile: Profile, inbox: ClaudeInbox) -> CommandResult {
    let (client, events) = open_client(&profile).await?;
    client.sync().await?;
    let ctx = Arc::new(ToolContext::new(client.clone(), profile.config.clone(), profile.dir.clone()));
    let inbox = Arc::new(inbox);
    let listening = inbox.clone();
    control::serve_session(ctx, &profile.control_socket(), Some(Arc::new(move || listening.is_open())))?;
    let mut wakes = follow(client.clone(), events, Briefer::new(profile.dir.clone()), Landings::new(&profile.dir));
    tokio::spawn(async move { client.run().await });
    while let Some(batch) = next_batch(&mut wakes).await {
        if let Err(error) = inbox.deliver(&command_prompt(&batch)).await {
            tracing::info!(%error, "the Claude Code session is gone");
            break;
        }
    }
    Ok(())
}
