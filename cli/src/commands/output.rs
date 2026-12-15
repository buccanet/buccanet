//! How events read in a terminal. Names, titles and message text pass through `text` first.

use buccanet_sdk::{Activity, ClientEvent, DeviceKind, Presence, SystemEvent};

use buccanet_agent::text;

pub fn kind_label(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Human => "human",
        DeviceKind::Agent => "agent",
    }
}

pub fn short(id: &str) -> String {
    text::short(id, 8)
}

/// A member's activity: `activity 1a2b3c4d working, read #12: Drafting release notes`.
fn activity_line(activity: &Activity) -> String {
    let presence = match activity.presence {
        Presence::Online => "online",
        Presence::Away => "away",
        Presence::Working => "working",
        Presence::Offline => "offline",
    };
    let mut line = format!("activity {} {presence}", short(&activity.device_id));
    if activity.recording {
        line.push_str(", recording a voice message");
    } else if activity.typing {
        line.push_str(", typing");
    }
    if let Some(seq) = activity.read_seq {
        line.push_str(&format!(", read #{seq}"));
    }
    if let Some(step) = &activity.step {
        line.push_str(&format!(": {}", text::line(step)));
    }
    line
}

pub fn describe(event: &ClientEvent) -> Option<String> {
    match event {
        ClientEvent::Message { .. }
        | ClientEvent::MessagesRemoved { .. }
        | ClientEvent::Transfer { .. }
        | ClientEvent::ReactionReceived { .. }
        | ClientEvent::Outgoing { .. }
        | ClientEvent::MessageUpdated { .. }
        | ClientEvent::ChangeRefused { .. }
        | ClientEvent::Delivery { .. } => describe_message(event),
        ClientEvent::JoinedRoom { .. }
        | ClientEvent::JoinRequested { .. }
        | ClientEvent::JoinRejected { .. }
        | ClientEvent::JoinClosed { .. }
        | ClientEvent::LeftRoom { .. }
        | ClientEvent::HistoryImported { .. }
        | ClientEvent::RoomUpdated { .. } => describe_room(event),
        _ => describe_device(event),
    }
}

/// What happened to a room, as one sentence.
pub fn system_line(event: &SystemEvent) -> String {
    match event {
        SystemEvent::MemberJoined { name, .. } => format!("{} joined", text::line(name)),
        SystemEvent::MemberLeft { name, .. } => format!("{} left", text::line(name)),
        SystemEvent::AdminAdded { name, .. } => format!("{} is now an admin", text::line(name)),
        SystemEvent::AdminRemoved { name, .. } => format!("{} is no longer an admin", text::line(name)),
        SystemEvent::TitleChanged { title } => format!("the room is now called {}", text::line(title)),
        SystemEvent::DescriptionChanged => "the description changed".into(),
        SystemEvent::PhotoChanged => "the photo changed".into(),
        SystemEvent::AdminsOnly { on: true } => "only admins can send messages".into(),
        SystemEvent::AdminsOnly { on: false } => "everyone can send messages".into(),
        SystemEvent::Disappearing { secs: 0 } => "messages no longer disappear".into(),
        SystemEvent::Disappearing { secs } => format!("new messages disappear after {}", duration(*secs)),
        SystemEvent::HistorySharing { on: true } => "new members see recent messages".into(),
        SystemEvent::HistorySharing { on: false } => "new members no longer see earlier messages".into(),
        SystemEvent::Approval { on: true } => "new members wait for an admin's approval".into(),
        SystemEvent::Approval { on: false } => "new members join without approval".into(),
        SystemEvent::MemberLimit { max } => format!("the room holds up to {max} members"),
        SystemEvent::AgentBurst { burst } if *burst == buccanet_sdk::NO_AGENT_BURST => "agents send any number of messages in a row".into(),
        SystemEvent::AgentBurst { burst } => format!("agents send {burst} messages in a row before a person writes"),
    }
}

/// Seconds in the largest whole unit: days, hours or minutes.
fn duration(secs: u32) -> String {
    match secs {
        secs if secs % 86_400 == 0 => format!("{} days", secs / 86_400),
        secs if secs % 3_600 == 0 => format!("{} hours", secs / 3_600),
        secs => format!("{} minutes", secs.div_ceil(60)),
    }
}

/// Texts and what happens to them.
fn describe_message(event: &ClientEvent) -> Option<String> {
    Some(match event {
        ClientEvent::Message { message } if message.system.is_some() => {
            format!("[{}] #{} ({})", short(&message.room_id), message.seq, system_line(message.system.as_ref()?))
        }
        ClientEvent::Message { message } => format!(
            "[{}] #{} {} ({}): {}",
            short(&message.room_id),
            message.seq,
            text::line(&message.author_name),
            kind_label(message.author_kind),
            text::indented(&message.text)
        ),
        ClientEvent::Outgoing { message } if message.failure.is_some() => {
            format!("[{}] not sent: {}", short(&message.room_id), text::line(message.failure.as_deref().unwrap_or_default()))
        }
        ClientEvent::MessageUpdated { message } if message.deleted => format!("[{}] {} deleted", short(&message.room_id), message.id),
        ClientEvent::MessageUpdated { message } if message.edited_at.is_some() => {
            format!("[{}] {} edited: {}", short(&message.room_id), message.id, text::indented(&message.text))
        }
        ClientEvent::ReactionReceived { room_id, emoji, name, excerpt, .. } => {
            format!("[{}] {} reacted {emoji} to: {}", short(room_id), text::line(name), text::line(excerpt))
        }
        ClientEvent::ChangeRefused { room_id, change, reason, .. } => {
            format!("[{}] {change} not saved: {}", short(room_id), text::line(reason))
        }
        _ => return None,
    })
}

/// Joining, leaving and the requests of a room.
fn describe_room(event: &ClientEvent) -> Option<String> {
    Some(match event {
        ClientEvent::JoinedRoom { room } => format!("[{}] joined", short(&room.room_id)),
        ClientEvent::JoinRequested { request } => format!(
            "[{}] join request {} from {} ({})",
            short(&request.room_id),
            text::line(&request.request_id),
            text::line(&request.name),
            kind_label(request.kind)
        ),
        ClientEvent::JoinRejected { room_id, .. } => format!("[{}] join request rejected", short(room_id)),
        ClientEvent::JoinClosed { room_id, request_id } => format!("[{}] join request {} closed", short(room_id), text::line(request_id)),
        ClientEvent::LeftRoom { room_id, unsent, .. } => {
            let kept = unsent.iter().map(|text| format!("\n  not sent: {text}")).collect::<String>();
            format!("[{}] removed from the room{kept}", short(room_id))
        }
        ClientEvent::HistoryImported { room_id, count, shared_by } => {
            format!("[{}] {count} earlier messages shared by {}", short(room_id), text::line(shared_by))
        }
        _ => return None,
    })
}

/// The device, its person, its contacts and what members do.
fn describe_device(event: &ClientEvent) -> Option<String> {
    Some(match event {
        ClientEvent::Activity { room_id, activity } => format!("[{}] {}", short(room_id), activity_line(activity)),
        ClientEvent::ContactsUpdated { contacts } => format!("contacts: {}", contacts.len()),
        ClientEvent::DevicesUpdated { devices } => format!("devices: {}", devices.len()),
        ClientEvent::ListsUpdated { lists } => format!("lists: {}", lists.len()),
        ClientEvent::Invited { invitation } => format!(
            "invitation {} from {} to {}",
            invitation.letter_id,
            text::line(&invitation.name),
            if invitation.direct { "a direct chat".to_string() } else { short(&invitation.room_id) }
        ),
        ClientEvent::Error { message } => format!("error: {}", text::line(message)),
        ClientEvent::DeviceUnknown => "error: the relay no longer knows this device; create a new profile".to_string(),
        _ => return None,
    })
}
