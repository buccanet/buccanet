//! What an agent does to messages beyond sending one: answer a message, react to it, edit or
//! delete its own, answer a poll or an event. Messages are named by the `id` that read_messages
//! shows; the same rules as for people decide what each agent may do.

use buccanet_sdk::RsvpAnswer;
use serde_json::{Value, json};

use super::rpc::RpcError;
use super::tools::{ToolContext, ToolOutput, arg, tool, with_room};
use crate::guard;

pub const NAMES: [&str; 6] = ["reply_to_message", "react_to_message", "edit_message", "delete_message", "vote_in_poll", "answer_event"];

pub fn definitions(room: &Value) -> Vec<Value> {
    let message = json!({ "type": "string", "description": "The message id read_messages shows, such as id=Qk3x…" });
    vec![
        tool(
            "reply_to_message",
            "Answer one message: your text shows with a quote of it, so the room sees what you answer.",
            json!({ "roomId": room, "messageId": message, "text": { "type": "string" } }),
            &["roomId", "messageId", "text"],
        ),
        tool(
            "react_to_message",
            "React to a message with one emoji, replacing your reaction; an empty emoji takes it back.",
            json!({ "roomId": room, "messageId": message, "emoji": { "type": "string" } }),
            &["roomId", "messageId", "emoji"],
        ),
        tool(
            "edit_message",
            "Give one of your own messages a new text, within 15 minutes of sending it.",
            json!({ "roomId": room, "messageId": message, "text": { "type": "string" } }),
            &["roomId", "messageId", "text"],
        ),
        tool(
            "delete_message",
            "Delete one of your own messages for everyone, within two days of sending it.",
            json!({ "roomId": room, "messageId": message }),
            &["roomId", "messageId"],
        ),
        tool(
            "vote_in_poll",
            "Answer a poll with the numbers of the options you choose, from 0; none takes your answer back.",
            json!({ "roomId": room, "messageId": message, "choices": { "type": "array", "items": { "type": "integer", "minimum": 0 } } }),
            &["roomId", "messageId", "choices"],
        ),
        tool(
            "answer_event",
            "Answer an event: going, maybe, declined, or none to take your answer back.",
            json!({ "roomId": room, "messageId": message, "answer": { "type": "string", "enum": ["going", "maybe", "declined", "none"] } }),
            &["roomId", "messageId", "answer"],
        ),
    ]
}

pub async fn call(ctx: &ToolContext, name: &str, args: &Value) -> Result<ToolOutput, RpcError> {
    let message = arg(args, "messageId")?.to_string();
    let args = args.clone();
    let name = name.to_string();
    with_room(ctx, &args.clone(), move |ctx, room| Box::pin(async move { act(ctx, &name, &room, &message, &args).await })).await
}

async fn act(ctx: &ToolContext, name: &str, room: &str, message: &str, args: &Value) -> ToolOutput {
    let text = args.get("text").and_then(Value::as_str).unwrap_or_default();
    if matches!(name, "reply_to_message" | "edit_message")
        && let Err(leak) = guard::check_sender(ctx.config.kind, text)
    {
        return ToolOutput::failed(leak.to_string());
    }
    let client = &ctx.client;
    let done = match name {
        "reply_to_message" => {
            client.send_reply(room, text, message).await.map(|sent| format!("Sent as #{}, answering {message}.", sent.seq))
        }
        "react_to_message" => {
            let emoji = args.get("emoji").and_then(Value::as_str).unwrap_or_default();
            client.react(room, message, emoji).await.map(|_| format!("Reacted to {message}."))
        }
        "edit_message" => client.edit_message(room, message, text).await.map(|_| format!("Edited {message}.")),
        "delete_message" => client.delete_for_everyone(room, message).await.map(|()| format!("Deleted {message} for everyone.")),
        "vote_in_poll" => {
            let choices =
                args.get("choices").and_then(Value::as_array).map(|all| all.iter().filter_map(Value::as_u64).map(|n| n as u32).collect());
            client.vote(room, message, choices.unwrap_or_default()).await.map(|_| format!("Answered the poll {message}."))
        }
        _ => {
            let answer = match args.get("answer").and_then(Value::as_str) {
                Some("going") => RsvpAnswer::Going,
                Some("maybe") => RsvpAnswer::Maybe,
                Some("declined") => RsvpAnswer::Declined,
                _ => RsvpAnswer::None,
            };
            client.rsvp(room, message, answer).await.map(|_| format!("Answered the event {message}."))
        }
    };
    match done {
        Ok(text) => ToolOutput::ok(text, json!({ "roomId": room, "messageId": message })),
        Err(error) => ToolOutput::failed(error.to_string()),
    }
}
