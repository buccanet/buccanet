//! Plain commands to drive a profile by hand or from scripts.

use std::sync::Arc;

use buccanet_sdk::{ChatMessage, Client, ClientEvent, DeviceKind, NO_AGENT_BURST, RoomInfo, RoomPolicy};
use clap::ValueEnum;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};

use super::CommandResult;
use super::output::{describe, kind_label};
use crate::attachment_files::AttachmentFiles;
use crate::guard;
use crate::host::{Events, open_client};
use crate::mcp::control::{self, Backend};
use crate::mcp::reading::attached_line;
use crate::mcp::tools::ToolContext;
use crate::profile::{self, Profile, ProfileError};
use buccanet_agent::{Paths, text};

#[derive(Clone, Copy, ValueEnum)]
pub enum KindArg {
    Human,
    Agent,
}

impl From<KindArg> for DeviceKind {
    fn from(kind: KindArg) -> Self {
        match kind {
            KindArg::Human => DeviceKind::Human,
            KindArg::Agent => DeviceKind::Agent,
        }
    }
}

pub(crate) async fn open(name: &str) -> Result<(Profile, Client, Events), Box<dyn std::error::Error>> {
    connect(Profile::open(name)?).await
}

async fn connect(profile: Profile) -> Result<(Profile, Client, Events), Box<dyn std::error::Error>> {
    let (client, events) = open_client(&profile).await?;
    client.sync().await?;
    Ok((profile, client, events))
}

/// A room id, or a unique prefix of one.
pub async fn resolve_room(client: &Client, room: &str) -> Result<String, Box<dyn std::error::Error>> {
    let matches: Vec<String> = client.rooms().await.into_iter().map(|info| info.room_id).filter(|id| id.starts_with(room)).collect();
    match matches.as_slice() {
        [one] => Ok(one.clone()),
        [] => Err(format!("no room matches {room}").into()),
        _ => Err(format!("{room} matches several rooms").into()),
    }
}

/// How a command reaches its profile: it opens the profile, or the long running process that
/// holds it (`tail`, `chat`, an MCP server, a connector) acts for it on the control socket.
enum Access {
    Direct(Client),
    Owner(Backend),
}

async fn access(name: &str) -> Result<Access, Box<dyn std::error::Error>> {
    match Profile::open(name) {
        Ok(profile) => Ok(Access::Direct(connect(profile).await?.1)),
        Err(ProfileError::Locked(..)) => Ok(Access::Owner(Backend::Remote(profile::control_socket(name)?))),
        Err(error) => Err(error.into()),
    }
}

/// Runs a tool in the owning process and returns its structured result.
async fn through_owner(owner: &Backend, tool: &str, args: Value) -> Result<Value, Box<dyn std::error::Error>> {
    let output = owner.call(tool, &args).await.map_err(|error| error.message)?;
    if output.is_error {
        return Err(output.text.into());
    }
    Ok(output.structured)
}

pub async fn rooms(name: &str) -> CommandResult {
    let rooms: Vec<RoomInfo> = match access(name).await? {
        Access::Direct(client) => client.rooms().await,
        Access::Owner(owner) => serde_json::from_value(through_owner(&owner, "list_rooms", json!({})).await?["rooms"].take())?,
    };
    for room in rooms {
        let members: Vec<String> =
            room.members.iter().map(|member| format!("{} ({})", text::line(&member.name), kind_label(member.kind))).collect();
        let title = room.name().map_or_else(|| "untitled".into(), |name| text::line(&name));
        println!("{} {title}: {}", text::line(&room.room_id), members.join(", "));
    }
    Ok(())
}

pub async fn create(name: &str, title: Option<String>, policy: RoomPolicy) -> CommandResult {
    let room_id = match access(name).await? {
        Access::Direct(client) => client.create_room(title, policy).await?.room_id,
        Access::Owner(owner) => {
            let mut args = json!({ "title": title, "approval": policy.approval, "maxMembers": policy.max_members });
            if policy.agent_burst != NO_AGENT_BURST {
                args["agentBurst"] = json!(policy.agent_burst);
            }
            let created = through_owner(&owner, "create_room", args).await?;
            created["roomId"].as_str().ok_or("the process that owns the profile returned no room id")?.to_string()
        }
    };
    println!("{room_id}");
    Ok(())
}

pub async fn invite(name: &str, room: &str) -> CommandResult {
    print!("{}", buccanet_sdk::invite_message(&invite_link(name, room).await?));
    Ok(())
}

/// A fresh invite link to a room, made by the profile or by the process that owns it.
pub async fn invite_link(name: &str, room: &str) -> Result<String, Box<dyn std::error::Error>> {
    let link = match access(name).await? {
        Access::Direct(client) => client.create_invite(&resolve_room(&client, room).await?).await?,
        Access::Owner(owner) => {
            let created = through_owner(&owner, "create_invite", json!({ "roomId": room })).await?;
            created["invite"].as_str().ok_or("the process that owns the profile returned no invite link")?.to_string()
        }
    };
    Ok(link)
}

/// Where a profile asks to join: an invite link, or the slug of a listed room.
pub enum JoinTarget<'a> {
    Invite(&'a str),
    Listing(&'a str),
}

pub async fn join(name: &str, target: JoinTarget<'_>) -> CommandResult {
    let (_profile, client, mut events) = open(name).await?;
    let pending = match target {
        JoinTarget::Invite(link) => client.join(link).await?,
        JoinTarget::Listing(slug) => client.join_listing(slug).await?,
    };
    eprintln!("waiting for an admin of room {} to approve request {}", pending.room_id, pending.request_id);
    let follower = client.clone();
    let task = tokio::spawn(async move { follower.run().await });
    while let Some(event) = events.recv().await {
        match event {
            ClientEvent::JoinedRoom { room } if room.room_id == pending.room_id => {
                println!("{}", room.room_id);
                break;
            }
            ClientEvent::JoinRejected { request_id, .. } if request_id == pending.request_id => {
                task.abort();
                return Err("the join request was rejected".into());
            }
            other => print_event(&other),
        }
    }
    client.sync().await?;
    task.abort();
    Ok(())
}

pub async fn send(name: &str, room: &str, text: &str) -> CommandResult {
    let seq = match access(name).await? {
        Access::Direct(client) => {
            guard::check_sender(client.kind(), text)?;
            client.send_text(&resolve_room(&client, room).await?, text).await?.seq
        }
        Access::Owner(owner) => {
            let sent = through_owner(&owner, "send_message", json!({ "roomId": room, "text": text })).await?;
            sent["seq"].as_u64().ok_or("the process that owns the profile returned no seq")?
        }
    };
    println!("{seq}");
    Ok(())
}

/// Lists a room's join requests; a profile held by another process answers through it.
pub async fn requests(name: &str, room: &str) -> CommandResult {
    tool(name, "list_requests", json!({ "roomId": room })).await
}

/// Lets a join request in, or turns it down; a profile held by another process acts through it.
pub async fn decide(name: &str, room: &str, request: &str, approve: bool) -> CommandResult {
    let action = if approve { "approve_member" } else { "reject_member" };
    tool(name, action, json!({ "roomId": room, "requestId": request })).await
}

/// Runs one MCP tool for a profile, on its device or through the process that owns it, and
/// prints its text.
pub async fn tool(name: &str, tool: &str, args: Value) -> CommandResult {
    let owner = match access(name).await? {
        Access::Direct(client) => {
            let context = ToolContext::new(client, profile::read_config(name)?, profile::dir(name)?);
            Backend::Local(Arc::new(context))
        }
        Access::Owner(owner) => owner,
    };
    let output = owner.call(tool, &args).await.map_err(|error| error.message)?;
    if output.is_error {
        return Err(output.text.into());
    }
    println!("{}", output.text);
    Ok(())
}

pub async fn leave(name: &str, room: &str) -> CommandResult {
    match access(name).await? {
        Access::Direct(client) => client.leave_room(&resolve_room(&client, room).await?).await?,
        Access::Owner(owner) => {
            through_owner(&owner, "leave_room", json!({ "roomId": room })).await?;
        }
    }
    println!("You left the room.");
    Ok(())
}

/// Shows the profile typing in a room for `seconds`, then stopped. The room stops showing typing a
/// few seconds after the last signal, so the signal goes again while the time runs.
pub async fn typing(name: &str, room: &str, seconds: u64, voice: bool) -> CommandResult {
    let Access::Direct(client) = access(name).await? else {
        return Err("another process owns this profile; stop it to show typing from the command line".into());
    };
    let room = resolve_room(&client, room).await?;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    let tell = |active: bool| {
        let (client, room) = (client.clone(), room.clone());
        async move { if voice { client.set_recording(&room, active).await } else { client.set_typing(&room, active).await } }
    };
    while std::time::Instant::now() < until {
        tell(true).await?;
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    tell(false).await?;
    println!("{} shown for {seconds} seconds.", if voice { "Recording" } else { "Typing" });
    Ok(())
}

/// Shares a contact of the profile in a room as a card, named by its name or person id.
pub async fn share_contact(name: &str, room: &str, person: &str) -> CommandResult {
    let Access::Direct(client) = access(name).await? else {
        return Err("another process owns this profile; stop it to share a contact from the command line".into());
    };
    let room = resolve_room(&client, room).await?;
    let wanted = person.to_lowercase();
    let contacts = client.contacts().await;
    let found = contacts.iter().find(|contact| contact.person_id == person || contact.name.to_lowercase() == wanted);
    let contact = found.ok_or_else(|| format!("{person} is not one of this profile's contacts"))?;
    client.queue_contact(&room, &contact.person_id).await?;
    client.flush_outbox().await;
    println!("Shared {} in the room.", contact.name);
    Ok(())
}

/// What `room-details` changes; a field left out stays as it is.
pub struct DetailsEdit {
    pub title: Option<String>,
    pub description: Option<String>,
    pub photo: Option<std::path::PathBuf>,
    pub settings: buccanet_sdk::SettingsEdit,
}

/// Changes a room's title, description, photo or settings as its admin, each as its own change
/// members see.
pub async fn room_details(name: &str, room: &str, edit: DetailsEdit) -> CommandResult {
    let Access::Direct(client) = access(name).await? else {
        return Err("another process owns this profile; stop it to change the room from the command line".into());
    };
    let room = resolve_room(&client, room).await?;
    if let Some(title) = edit.title {
        client.rename_room(&room, &title).await?;
    }
    if let Some(description) = edit.description {
        client.set_room_description(&room, &description).await?;
    }
    if let Some(path) = edit.photo {
        let bytes = std::fs::read(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        client.set_room_photo(&room, bytes).await?;
    }
    if edit.settings != buccanet_sdk::SettingsEdit::default() {
        client.set_room_settings(&room, edit.settings).await?;
    }
    println!("The room is changed.");
    Ok(())
}

/// Every message a profile keeps for a room.
const READ_LIMIT: u64 = 1000;

pub async fn read(name: &str, room: &str, after: u64) -> CommandResult {
    let (messages, paths): (Vec<ChatMessage>, Paths) = match access(name).await? {
        Access::Direct(client) => {
            let room = resolve_room(&client, room).await?;
            let messages = client.messages(&room, after).await?;
            if let Some(newest) = messages.last() {
                client.mark_read(&room, newest.seq).await?;
            }
            let paths = AttachmentFiles::new(&profile::dir(name)?).paths(&client, &messages).await;
            (messages, paths)
        }
        Access::Owner(owner) => {
            let args = json!({ "roomId": room, "afterSeq": after, "limit": READ_LIMIT });
            let mut read = through_owner(&owner, "read_messages", args).await?;
            (serde_json::from_value(read["messages"].take())?, serde_json::from_value(read["files"].take()).unwrap_or_default())
        }
    };
    for message in messages {
        let attached = attached_line(&message, &paths);
        print_event(&ClientEvent::Message { message });
        if let Some(attached) = attached {
            println!("  {attached}");
        }
    }
    Ok(())
}

fn print_event(event: &ClientEvent) {
    if let Some(line) = describe(event) {
        println!("{line}");
    }
}

pub async fn tail(name: &str) -> CommandResult {
    let (profile, client, mut events) = open(name).await?;
    control::serve_profile(&profile, &client)?;
    let follower = client.clone();
    tokio::spawn(async move { follower.run().await });
    while let Some(event) = events.recv().await {
        print_event(&event);
    }
    Ok(())
}

/// Prints the messages that reached the profile since it last ran, or else waits up to
/// `timeout` for the next ones, then exits: an agent without a harness loops on it.
pub async fn wait(name: &str, timeout: std::time::Duration) -> CommandResult {
    let (profile, client, mut events) = open(name).await?;
    control::serve_profile(&profile, &client)?;
    let me = client.device_id();
    let mut arrived = false;
    while let Ok(event) = events.try_recv() {
        arrived |= print_arrival(&event, &me);
    }
    if arrived {
        return Ok(());
    }
    let follower = client.clone();
    let task = tokio::spawn(async move { follower.run().await });
    let next = async {
        while let Some(event) = events.recv().await {
            if print_arrival(&event, &me) {
                break;
            }
        }
        while let Ok(event) = events.try_recv() {
            print_arrival(&event, &me);
        }
    };
    if tokio::time::timeout(timeout, next).await.is_err() {
        println!("No new message for {} seconds. Run wait again to keep listening.", timeout.as_secs());
    }
    task.abort();
    Ok(())
}

/// Prints a message meant for this agent, as the wake rules decide; true when it was one.
fn print_arrival(event: &ClientEvent, me: &str) -> bool {
    let arrival = matches!(event, ClientEvent::Message { message } if crate::wake::wakes(message, me));
    if arrival {
        print_event(event);
    }
    arrival
}

pub async fn chat(name: &str, room: &str) -> CommandResult {
    let (profile, client, mut events) = open(name).await?;
    control::serve_profile(&profile, &client)?;
    let room = resolve_room(&client, room).await?;
    while events.try_recv().is_ok() {}
    for message in client.messages(&room, 0).await? {
        print_event(&ClientEvent::Message { message });
    }
    let follower = client.clone();
    tokio::spawn(async move { follower.run().await });
    tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            print_event(&event);
        }
    });
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        if let Err(error) = client.send_text(&room, &line).await {
            eprintln!("not sent: {error}");
        }
    }
    Ok(())
}
