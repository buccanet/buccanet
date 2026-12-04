//! `/contacts` and `/contact` in the terminal UI: the persons chosen as contacts, adding one met in
//! the open room, from a contact link or from a friend name, and the link and the one time friend
//! name that add the person here.

use buccanet_sdk::Contact;

use super::app::App;
use buccanet_agent::text;

const USAGE: &str = "Use /contact add <name, link or @friendName>, /contact remove <name>, /contact link or /contact handle.";

fn listed(contacts: &[Contact]) -> String {
    if contacts.is_empty() {
        return "No contacts yet. /contact add <name> adds someone from the open room.".into();
    }
    let names: Vec<String> = contacts.iter().map(|contact| text::line(&contact.name)).collect();
    format!("Contacts: {}.", names.join(", "))
}

pub async fn list(app: &App) -> String {
    listed(&app.client.contacts().await)
}

pub async fn run(app: &mut App, rest: &str) -> Result<String, String> {
    let (action, target) = rest.split_once(' ').map_or((rest, ""), |(action, target)| (action, target.trim()));
    let changed = match action {
        "link" => return link(app).await,
        "handle" => return handle(app).await,
        "add" if target.contains("/contact#") => app.client.add_contact_link(target).await,
        "add" if target.starts_with('@') => app.client.claim_handle(target).await,
        "add" => app.client.add_contact(&person_here(app, target).await?).await,
        "remove" => app.client.remove_contact(&person_known(app, target).await?).await,
        _ => return Err(USAGE.into()),
    };
    changed.map(|contacts| listed(&contacts)).map_err(|error| error.to_string())
}

/// Copies the link that adds the person here as a contact.
async fn link(app: &App) -> Result<String, String> {
    let link = app.client.contact_link().await.map_err(|error| error.to_string())?;
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(link.clone())) {
        Ok(()) => Ok("Your contact link is copied. Whoever opens it can add you and message you.".into()),
        Err(_) => Ok(format!("Your contact link: {link}")),
    }
}

/// Copies a fresh friend name that adds the person here once.
async fn handle(app: &App) -> Result<String, String> {
    let handle = app.client.create_handle().await.map_err(|error| error.to_string())?;
    let copied = arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(handle.name.clone())).is_ok();
    let shown = if copied { format!("{} is copied", handle.name) } else { format!("Your friend name is {}", handle.name) };
    Ok(format!("{shown}. The first person who adds it adds you, until {}.", handle.expires_at))
}

/// The person of a member of the open room, by name.
async fn person_here(app: &App, name: &str) -> Result<String, String> {
    let room = app.room().ok_or("Pick a room first.")?;
    let lowered = name.to_lowercase();
    let matches: Vec<_> = room.members.iter().filter(|member| member.name.to_lowercase() == lowered).collect();
    match matches.as_slice() {
        [member] => member.person_id.clone().ok_or_else(|| format!("{} has not shared who they are yet.", text::line(&member.name))),
        [] => Err(format!("Nobody named {} is in this room.", text::line(name))),
        _ => Err(format!("Several members are named {}.", text::line(name))),
    }
}

/// The person of a contact, by name.
async fn person_known(app: &App, name: &str) -> Result<String, String> {
    let lowered = name.to_lowercase();
    let contacts = app.client.contacts().await;
    let matches: Vec<&Contact> = contacts.iter().filter(|contact| contact.name.to_lowercase() == lowered).collect();
    match matches.as_slice() {
        [contact] => Ok(contact.person_id.clone()),
        [] => Err(format!("{} is not a contact.", text::line(name))),
        _ => Err(format!("Several contacts are named {}.", text::line(name))),
    }
}

/// The person a name names: a contact, or a member of the open room.
async fn person_named(app: &App, name: &str) -> Result<String, String> {
    match person_known(app, name).await {
        Ok(person) => Ok(person),
        Err(_) => person_here(app, name).await,
    }
}

/// `/dm <name>`: opens the direct chat with a contact or a member of the open room.
pub async fn dm(app: &mut App, name: &str) -> Result<String, String> {
    let person = person_named(app, name).await?;
    let room = app.client.open_direct(&person).await.map_err(|error| error.to_string())?;
    app.reload().await;
    if let Some(index) = app.rooms.iter().position(|known| known.room_id == room.room_id) {
        app.selected = index;
        app.load_messages().await;
    }
    Ok(format!("Direct chat with {} open; they join once they accept.", text::line(name)))
}

/// `/add <name>`: invites a contact into the open room.
pub async fn add(app: &mut App, name: &str) -> Result<String, String> {
    let room = app.room_id().ok_or("Pick a room first.")?;
    let person = person_known(app, name).await?;
    app.client.invite_contacts(&room, &[person]).await.map_err(|error| error.to_string())?;
    Ok(format!("{} is invited; they join once they accept, at once if you are their contact.", text::line(name)))
}

/// `/accept [name]` and `/decline [name]`: answers an invitation, the only one or the one from `name`.
pub async fn answer(app: &mut App, name: &str, accept: bool) -> Result<String, String> {
    let invitations = app.client.invitations().await;
    let lowered = name.to_lowercase();
    let matches: Vec<_> = invitations.iter().filter(|invitation| name.is_empty() || invitation.name.to_lowercase() == lowered).collect();
    let [invitation] = matches.as_slice() else {
        return Err(if invitations.is_empty() { "No invitation waits.".into() } else { "Name who invited you: /accept <name>.".into() });
    };
    let result = if accept {
        app.client.accept_invitation(&invitation.letter_id).await
    } else {
        app.client.decline_invitation(&invitation.letter_id).await
    };
    result.map_err(|error| error.to_string())?;
    Ok(if accept { format!("Asked to join {}'s room.", text::line(&invitation.name)) } else { "Declined.".into() })
}
