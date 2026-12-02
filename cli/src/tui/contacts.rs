//! `/contacts` and `/contact` in the terminal UI: the persons chosen as contacts, adding one met in
//! the open room or from a contact link, and the link that adds the person here.

use buccanet_sdk::Contact;

use super::app::App;
use buccanet_agent::text;

const USAGE: &str = "Use /contact add <name or link>, /contact remove <name> or /contact link.";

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
        "add" if target.contains("/contact#") => app.client.add_contact_link(target).await,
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
