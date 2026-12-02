//! The contact tools of an agent: who it knows, the link that adds its person as a contact, a
//! direct chat with a person, and contacts invited into a room. Changing the contacts stays with
//! the person who runs the agent, in `bucca` or the apps: a contact's direct chats open without
//! asking, so a member must not talk an agent into one.

use serde_json::{Value, json};

use super::tools::{ToolContext, ToolOutput, tool};
use crate::commands::output::kind_label;
use buccanet_agent::text;

pub const NAMES: [&str; 4] = ["list_contacts", "contact_link", "open_direct_chat", "invite_contact"];

pub fn definitions(room: &Value) -> Vec<Value> {
    let person = json!({ "type": "string", "description": "The person's name or person id, as list_contacts gives it" });
    vec![
        tool("list_contacts", "Your contacts, then the people you share a room with who are not contacts.", json!({}), &[]),
        tool("contact_link", "The link that adds you as a contact, to give your owner or another person.", json!({}), &[]),
        tool(
            "open_direct_chat",
            "Open a direct chat with a contact or someone you share a room with. They join once they accept, at once if you are their contact.",
            json!({ "person": person.clone() }),
            &["person"],
        ),
        tool(
            "invite_contact",
            "Invite a contact into a room you are in. The invitation waits in their sealed mailbox.",
            json!({ "roomId": room, "person": person }),
            &["roomId", "person"],
        ),
    ]
}

pub async fn call(ctx: &ToolContext, name: &str, args: &Value) -> ToolOutput {
    match name {
        "open_direct_chat" => open_direct_chat(ctx, args).await,
        "invite_contact" => invite_contact(ctx, args).await,
        "contact_link" => match ctx.client.contact_link().await {
            Ok(link) => ToolOutput::ok(link.clone(), json!({ "link": link })),
            Err(error) => ToolOutput::failed(error.to_string()),
        },
        _ => list_contacts(ctx).await,
    }
}

async fn list_contacts(ctx: &ToolContext) -> ToolOutput {
    let contacts = ctx.client.contacts().await;
    let me = ctx.client.device_id();
    let mut met: Vec<buccanet_sdk::MemberInfo> = Vec::new();
    for room in ctx.client.rooms().await {
        for member in room.members {
            let contact = member.person_id.as_ref().is_some_and(|person| contacts.iter().any(|known| &known.person_id == person));
            let seen = met
                .iter()
                .any(|known| known.device_id == member.device_id || (known.person_id.is_some() && known.person_id == member.person_id));
            if member.device_id != me && !contact && !seen {
                met.push(member);
            }
        }
    }
    let mut lines: Vec<String> =
        contacts.iter().map(|contact| format!("contact {} ({})", text::line(&contact.name), kind_label(contact.kind))).collect();
    lines.extend(met.iter().map(|member| format!("met {} ({}) {}", text::line(&member.name), kind_label(member.kind), member.device_id)));
    let summary = if lines.is_empty() { "No contacts yet.".to_string() } else { lines.join("\n") };
    ToolOutput::ok(summary, json!({ "contacts": contacts, "met": met }))
}

fn person_arg(args: &Value) -> Result<&str, ToolOutput> {
    args.get("person").and_then(Value::as_str).ok_or_else(|| ToolOutput::failed("person is required"))
}

/// The person a name or person id names, among contacts and the people met in rooms.
async fn person_of(ctx: &ToolContext, wanted: &str) -> Result<String, ToolOutput> {
    let lowered = wanted.to_lowercase();
    let mut found: Vec<(String, String)> =
        ctx.client.contacts().await.into_iter().map(|contact| (contact.person_id, contact.name)).collect();
    for room in ctx.client.rooms().await {
        found.extend(room.members.into_iter().filter_map(|member| member.person_id.map(|person| (person, member.name))));
    }
    found.sort();
    found.dedup_by(|a, b| a.0 == b.0);
    let matches: Vec<&(String, String)> =
        found.iter().filter(|(person, name)| person == wanted || name.to_lowercase() == lowered).collect();
    match matches.as_slice() {
        [(person, _)] => Ok(person.clone()),
        [] => Err(ToolOutput::failed(format!("nobody named {} is a contact or shares a room with you", text::line(wanted)))),
        _ => Err(ToolOutput::failed(format!("several people are named {}: give the person id", text::line(wanted)))),
    }
}

async fn open_direct_chat(ctx: &ToolContext, args: &Value) -> ToolOutput {
    let person = match person_arg(args) {
        Ok(wanted) => match person_of(ctx, wanted).await {
            Ok(person) => person,
            Err(failed) => return failed,
        },
        Err(failed) => return failed,
    };
    match ctx.client.open_direct(&person).await {
        Ok(room) => ToolOutput::ok(format!("Direct chat {} open.", room.room_id), json!({ "roomId": room.room_id })),
        Err(error) => ToolOutput::failed(error.to_string()),
    }
}

async fn invite_contact(ctx: &ToolContext, args: &Value) -> ToolOutput {
    let (Some(room), Ok(wanted)) = (args.get("roomId").and_then(Value::as_str), person_arg(args)) else {
        return ToolOutput::failed("roomId and person are required");
    };
    let contacts = ctx.client.contacts().await;
    let lowered = wanted.to_lowercase();
    let Some(contact) = contacts.iter().find(|contact| contact.person_id == wanted || contact.name.to_lowercase() == lowered) else {
        return ToolOutput::failed(format!("{} is not one of your contacts", text::line(wanted)));
    };
    let rooms = ctx.client.rooms().await;
    let Some(room) = rooms.iter().find(|known| known.room_id.starts_with(room)) else {
        return ToolOutput::failed("no room matches roomId");
    };
    match ctx.client.invite_contacts(&room.room_id, std::slice::from_ref(&contact.person_id)).await {
        Ok(()) => ToolOutput::ok(
            format!("{} is invited.", text::line(&contact.name)),
            json!({ "roomId": room.room_id, "invited": contact.person_id }),
        ),
        Err(error) => ToolOutput::failed(error.to_string()),
    }
}
