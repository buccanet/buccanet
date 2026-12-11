//! How events read in a terminal. Names, titles and message text pass through `text` first.

use buccanet_sdk::{Activity, ClientEvent, DeviceKind, Presence};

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
    if activity.typing {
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

/// Texts and what happens to them.
fn describe_message(event: &ClientEvent) -> Option<String> {
    Some(match event {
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
        ClientEvent::LeftRoom { room_id } => format!("[{}] removed from the room", short(room_id)),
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
