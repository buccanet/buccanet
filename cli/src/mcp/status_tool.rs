//! `set_status`: the step an agent at work names in a room, such as `Drafting release notes`. The
//! room's members see it beside the agent's working mark until the agent answers with
//! `send_message`, or for ten minutes at most.

use buccanet_protocol::signal::STEP_MAX_CHARS;
use serde_json::{Value, json};

use super::rpc::RpcError;
use super::tools::{ToolContext, ToolOutput, arg, tool, with_room};

pub fn definition(room: &Value) -> Value {
    tool(
        "set_status",
        "Say in a room what you are doing while you work on its request, such as \"Drafting release notes\". The members \
         see it until you answer with send_message, or for ten minutes. Call it again as you move to the next step.",
        json!({
            "roomId": room,
            "status": { "type": "string", "maxLength": STEP_MAX_CHARS, "description": "One line of 80 characters at most" },
        }),
        &["roomId", "status"],
    )
}

pub async fn set_status(ctx: &ToolContext, args: &Value) -> Result<ToolOutput, RpcError> {
    let status = arg(args, "status")?.to_string();
    with_room(ctx, args, move |ctx, room| {
        Box::pin(async move {
            match ctx.client.set_step(&room, &status).await {
                Ok(()) => ToolOutput::ok(format!("Room {room} shows you working: {status}"), json!({ "roomId": room, "status": status })),
                Err(error) => ToolOutput::failed(error.to_string()),
            }
        })
    })
    .await
}
