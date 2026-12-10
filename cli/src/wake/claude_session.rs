//! A Claude Code session that joins from inside the chat. The agent runs `bucca join <link>`;
//! that starts this process, tied to the session: it owns the session's agent profile, answers
//! the agent's `bucca send` and `bucca read` on the control socket, and writes new room
//! messages into the session inbox so Claude wakes on its own.

use std::path::Path;
use std::sync::Arc;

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

/// Where a prompt the session could not take waits for the next process that serves it.
const UNDELIVERED: &str = "undelivered.txt";

/// Runs until the session is gone: a refused delivery means nobody is left to wake. The prompt
/// it refused stays in the profile, and the next process, which the session's next command
/// starts with its current inbox, delivers it first.
pub async fn serve(profile: Profile, inbox: ClaudeInbox) -> CommandResult {
    let (client, events) = open_client(&profile).await?;
    client.sync().await?;
    let ctx = Arc::new(ToolContext::new(client.clone(), profile.config.clone(), profile.dir.clone()));
    let inbox = Arc::new(inbox);
    let listening = inbox.clone();
    control::serve_session(ctx, &profile.control_socket(), Some(Arc::new(move || listening.is_open())))?;
    let mut wakes = follow(client.clone(), events, Briefer::new(profile.dir.clone()));
    tokio::spawn(async move { client.run().await });
    let undelivered = profile.dir.join(UNDELIVERED);
    let mut prompt = std::fs::read_to_string(&undelivered).ok();
    loop {
        if let Some(text) = prompt.take()
            && let Err(error) = deliver(&inbox, &undelivered, &text).await
        {
            tracing::info!(%error, "the Claude Code session is gone");
            break;
        }
        let Some(batch) = next_batch(&mut wakes).await else { break };
        prompt = Some(command_prompt(&batch));
    }
    Ok(())
}

/// Delivers a prompt, and keeps it in `undelivered` until the session has taken it.
async fn deliver(inbox: &ClaudeInbox, undelivered: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(undelivered, text)?;
    inbox.deliver(text).await?;
    std::fs::remove_file(undelivered)
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncReadExt;
    use tokio::net::UnixListener;

    use super::*;

    #[tokio::test]
    async fn a_prompt_the_session_refuses_waits_until_one_takes_it() {
        let dir = std::env::temp_dir().join(format!("bucca-undelivered-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (socket, undelivered) = (dir.join("1.sock"), dir.join(UNDELIVERED));
        let inbox = ClaudeInbox::at(socket.clone(), "token");
        assert!(deliver(&inbox, &undelivered, "m1").await.is_err());
        assert_eq!(std::fs::read_to_string(&undelivered).unwrap(), "m1");
        let listener = UnixListener::bind(&socket).unwrap();
        let received = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut text = String::new();
            stream.read_to_string(&mut text).await.unwrap();
            text
        });
        deliver(&inbox, &undelivered, "m1").await.unwrap();
        assert!(received.await.unwrap().contains("\"content\":\"m1\""));
        assert!(!undelivered.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
