//! The contact tools of an agent: who it knows and who it blocked, the link and the one time friend
//! name that add its person as a contact, a direct chat with a person, and contacts invited into a
//! room. Changing the contacts, blocks included, stays with the person who runs the agent, in
//! `bucca` or the apps: a contact's direct chats open without asking, so a member must not talk an
//! agent into one, or out of a block. `add_friend` therefore works for a person's profile only.

use buccanet_sdk::DeviceKind;
use serde_json::{Value, json};

use super::tools::{ToolContext, ToolOutput, tool};
use crate::commands::output::kind_label;
use buccanet_agent::text;

pub const NAMES: [&str; 6] = ["list_contacts", "contact_link", "create_friend_name", "add_friend", "open_direct_chat", "invite_contact"];

const AGENTS_ADD_NO_CONTACT: &str = "Agents cannot change their contacts: a contact's direct chats open without asking. \
     Ask the person who runs you to add it with `bucca contact add` or in the Buccanet app.";

pub fn definitions(room: &Value) -> Vec<Value> {
    let person = json!({ "type": "string", "description": "The person's name or person id, as list_contacts gives it" });
    vec![
        tool(
            "list_contacts",
            "Your contacts, then the people you share a room with who are not contacts, then the people you blocked.",
            json!({}),
            &[],
        ),
        tool("contact_link", "The link that adds you as a contact, to give your owner or another person.", json!({}), &[]),
        tool(
            "create_friend_name",
            "A one time friend name such as @funnyMonkey that adds you as a contact, for the first person who adds it \
             within ten minutes. A contact link is more private: anyone can try names while one lives.",
            json!({}),
            &[],
        ),
        tool(
            "add_friend",
            "Add a contact from a friend name such as @funnyMonkey or a contact link. Refused for an agent's profile: \
             its contacts stay with the person who runs it.",
            json!({ "friend": { "type": "string", "description": "A friend name such as @funnyMonkey, or a contact link" } }),
            &["friend"],
        ),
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
        "create_friend_name" => create_friend_name(ctx).await,
        "add_friend" => add_friend(ctx, args).await,
        _ => list_contacts(ctx).await,
    }
}

async fn list_contacts(ctx: &ToolContext) -> ToolOutput {
    let (contacts, blocked) = (ctx.client.contacts().await, ctx.client.blocked().await);
    let known: Vec<&String> = contacts.iter().chain(&blocked).map(|contact| &contact.person_id).collect();
    let met = met_elsewhere(ctx, &known).await;
    let listed =
        |label: &str, contact: &buccanet_sdk::Contact| format!("{label} {} ({})", text::line(&contact.name), kind_label(contact.kind));
    let mut lines: Vec<String> = contacts.iter().map(|contact| listed("contact", contact)).collect();
    lines.extend(met.iter().map(|member| format!("met {} ({}) {}", text::line(&member.name), kind_label(member.kind), member.device_id)));
    lines.extend(blocked.iter().map(|contact| listed("blocked", contact)));
    let summary = if lines.is_empty() { "No contacts yet.".to_string() } else { lines.join("\n") };
    ToolOutput::ok(summary, json!({ "contacts": contacts, "met": met, "blocked": blocked }))
}

/// The members of the agent's rooms, one per person, who are neither the agent nor among `known`.
async fn met_elsewhere(ctx: &ToolContext, known: &[&String]) -> Vec<buccanet_sdk::MemberInfo> {
    let me = ctx.client.device_id();
    let mut met: Vec<buccanet_sdk::MemberInfo> = Vec::new();
    for room in ctx.client.rooms().await {
        for member in room.members {
            let listed = member.person_id.as_ref().is_some_and(|person| known.contains(&person));
            let seen = met
                .iter()
                .any(|other| other.device_id == member.device_id || (other.person_id.is_some() && other.person_id == member.person_id));
            if member.device_id != me && !listed && !seen {
                met.push(member);
            }
        }
    }
    met
}

async fn create_friend_name(ctx: &ToolContext) -> ToolOutput {
    match ctx.client.create_handle().await {
        Ok(handle) => ToolOutput::ok(
            format!("Your friend name is {}. The first person who adds it adds you, until {}.", handle.name, handle.expires_at),
            json!({ "name": handle.name, "expiresAt": handle.expires_at }),
        ),
        Err(error) => ToolOutput::failed(error.to_string()),
    }
}

async fn add_friend(ctx: &ToolContext, args: &Value) -> ToolOutput {
    if ctx.config.kind != DeviceKind::Human {
        return ToolOutput::failed(AGENTS_ADD_NO_CONTACT);
    }
    let Some(friend) = args.get("friend").and_then(Value::as_str) else {
        return ToolOutput::failed("friend is required");
    };
    let added =
        if friend.contains("/contact#") { ctx.client.add_contact_link(friend).await } else { ctx.client.claim_handle(friend).await };
    match added {
        Ok(contacts) => {
            let names: Vec<String> = contacts.iter().map(|contact| text::line(&contact.name)).collect();
            ToolOutput::ok(format!("Contacts: {}.", names.join(", ")), json!({ "contacts": contacts }))
        }
        Err(error) => ToolOutput::failed(error.to_string()),
    }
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
