//! The contact tools of an agent: who it knows, and the link that adds its person as a contact.
//! Changing the contacts stays with the person who runs the agent, in `bucca` or the apps: a
//! contact's direct chats open without asking, so a member must not talk an agent into one.

use serde_json::{Value, json};

use super::tools::{ToolContext, ToolOutput, tool};
use crate::commands::output::kind_label;
use buccanet_agent::text;

pub const NAMES: [&str; 2] = ["list_contacts", "contact_link"];

pub fn definitions() -> Vec<Value> {
    vec![
        tool("list_contacts", "Your contacts, then the people you share a room with who are not contacts.", json!({}), &[]),
        tool("contact_link", "The link that adds you as a contact, to give your owner or another person.", json!({}), &[]),
    ]
}

pub async fn call(ctx: &ToolContext, name: &str) -> ToolOutput {
    match name {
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
