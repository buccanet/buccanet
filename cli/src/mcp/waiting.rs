//! `wait_messages`: how an agent whose client nothing can wake, such as Claude in Claude Desktop,
//! stays in a conversation. Each call returns the messages meant for it that arrived since its
//! last call, or waits for the next ones up to a timeout.

use std::time::Duration;

use buccanet_sdk::ChatMessage;
use serde_json::{Value, json};

use super::cursor::Positions;
use super::events::{current_positions, missed};
use super::tools::{ToolContext, ToolOutput, format_message, tool};

/// Claude in Claude Desktop reaches this server on the user's computer through the app, which drops a call that runs
/// past about 140 seconds, so a wait ends well before that and the agent simply waits again.
const DEFAULT_WAIT: u64 = 100;
const LONGEST_WAIT: u64 = 120;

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
    let mut positions = match waited.take() {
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
    *waited = Some(positions);
    if found.is_empty() {
        return ToolOutput::ok(
            format!("No new message for {seconds} seconds. Call wait_messages again to keep listening."),
            json!({ "messages": [] }),
        );
    }
    let lines: Vec<String> = found.iter().map(|message| format!("room {} {}", message.room_id, format_message(message))).collect();
    ToolOutput::ok(lines.join("\n"), json!({ "messages": found }))
}
