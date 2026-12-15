//! `wait_messages`: how an agent whose client nothing can wake, such as Claude in Claude Desktop,
//! stays in a conversation. Each call returns the messages meant for it that arrived since its
//! last call, or waits for the next ones up to a timeout. Where the last call stopped is saved
//! with the profile, so a server started again, such as after the app restarts, resumes there
//! and hands over what came while it was off.

use std::collections::BTreeMap;
use std::time::Duration;

use buccanet_sdk::ChatMessage;
use serde_json::{Value, json};

use super::cursor::Positions;
use super::events::{current_positions, missed};
use super::reading::format_message;
use super::tools::{ToolContext, ToolOutput, tool};
use crate::attachment_files::AttachmentFiles;

/// Claude in Claude Desktop reaches this server on the user's computer through the app, which drops a call that runs
/// past about 140 seconds, so a wait ends well before that and the agent simply waits again.
const DEFAULT_WAIT: u64 = 100;
const LONGEST_WAIT: u64 = 120;
/// The profile file holding where the last wait stopped, room by room.
const POSITIONS_FILE: &str = "wait-positions.json";

/// Where the last wait of this profile stopped, from an earlier run of the server.
fn saved_positions(ctx: &ToolContext) -> Option<Positions> {
    serde_json::from_slice(&std::fs::read(ctx.profile_dir.join(POSITIONS_FILE)).ok()?).ok()
}

/// Saves where this wait stopped, for the rooms the profile is still in.
async fn save_positions(ctx: &ToolContext, positions: &Positions) {
    let rooms: Vec<String> = ctx.client.rooms().await.into_iter().map(|room| room.room_id).collect();
    let kept: Positions = positions.iter().filter(|(room, _)| rooms.contains(room)).map(|(room, seq)| (room.clone(), *seq)).collect();
    let path = ctx.profile_dir.join(POSITIONS_FILE);
    let written = serde_json::to_vec(&kept).map_err(std::io::Error::other).and_then(|bytes| std::fs::write(&path, bytes));
    if let Err(error) = written {
        tracing::warn!("{}: {error}", path.display());
    }
}

pub fn definition() -> Value {
    tool(
        "wait_messages",
        "Wait for new messages meant for you in your rooms. Returns them as soon as one arrives, or after the timeout \
         with none. Call it again after answering, for as long as the person you work for wants you in the conversation.",
        json!({ "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": LONGEST_WAIT, "description": "Default 100" } }),
        &[],
    )
}

/// The messages meant for this agent after `positions`, which move past them.
async fn arrivals(ctx: &ToolContext, positions: &mut Positions) -> Vec<ChatMessage> {
    let me = ctx.client.device_id();
    let found = missed(&ctx.client, positions, None).await;
    for message in &found {
        let position = positions.entry(message.room_id.clone()).or_insert(0);
        *position = (*position).max(message.seq);
    }
    found.into_iter().filter(|message| crate::wake::wakes(message, &me)).collect()
}

pub async fn wait_messages(ctx: &ToolContext, args: &Value) -> ToolOutput {
    let seconds = args.get("timeoutSeconds").and_then(Value::as_u64).unwrap_or(DEFAULT_WAIT).clamp(1, LONGEST_WAIT);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(seconds);
    let mut waited = ctx.waited.lock().await;
    let mut positions = match waited.take().or_else(|| saved_positions(ctx)) {
        Some(positions) => positions,
        None => current_positions(&ctx.client).await,
    };
    let found = loop {
        let next = ctx.arrivals.notified();
        let found = arrivals(ctx, &mut positions).await;
        if !found.is_empty() || tokio::time::timeout_at(deadline, next).await.is_err() {
            break found;
        }
    };
    save_positions(ctx, &positions).await;
    *waited = Some(positions);
    if found.is_empty() {
        return ToolOutput::ok(
            format!("No new message for {seconds} seconds. Call wait_messages again to keep listening."),
            json!({ "messages": [] }),
        );
    }
    take_up(ctx, &found).await;
    let paths = AttachmentFiles::new(&ctx.profile_dir).paths(&ctx.client, &found).await;
    let lines: Vec<String> = found.iter().map(|message| format!("room {} {}", message.room_id, format_message(message, &paths))).collect();
    ToolOutput::ok(lines.join("\n"), json!({ "messages": found, "files": paths }))
}

/// The agent has read what came and works on it: its rooms see it working until it answers.
async fn take_up(ctx: &ToolContext, found: &[ChatMessage]) {
    let mut newest: BTreeMap<&str, u64> = BTreeMap::new();
    for message in found {
        let seq = newest.entry(message.room_id.as_str()).or_insert(0);
        *seq = (*seq).max(message.seq);
    }
    for (room, seq) in newest {
        let _ = ctx.client.mark_read(room, seq).await;
        let _ = ctx.client.set_working(room, true).await;
    }
}
