//! `bucca contacts` and `bucca contact`: the persons a profile chose as contacts, the link that
//! adds its own person, and one time friend names. A contact's direct chats open without asking.

use buccanet_protocol::handle::HandleName;
use buccanet_sdk::{Client, Contact};
use clap::Subcommand;

use super::CommandResult;
use super::debug::open;
use super::output::kind_label;
use buccanet_agent::text;

#[derive(Debug, Subcommand)]
pub enum ContactAction {
    /// Add a contact: a contact link, a friend name such as @funnyMonkey, or the name or person
    /// id of someone you share a room with.
    Add { target: String },
    /// Remove a contact, by name or person id.
    Remove { person: String },
    /// Block a person: its invitations are dropped.
    Block { person: String },
    /// Print the link that adds this profile's person as a contact.
    Link,
    /// Print a friend name such as @funnyMonkey that adds this profile's person once, within ten minutes.
    Handle,
}

fn print(contacts: &[Contact]) {
    if contacts.is_empty() {
        println!("No contacts yet.");
    }
    for contact in contacts {
        let blocked = if contact.blocked { " blocked" } else { "" };
        println!(
            "{} ({}) {} · {} devices{blocked}",
            text::line(&contact.name),
            kind_label(contact.kind),
            contact.person_id,
            contact.devices.len()
        );
    }
}

pub async fn list(profile: &str) -> CommandResult {
    let (_profile, client, _events) = open(profile).await?;
    print(&client.contacts().await);
    Ok(())
}

pub async fn change(profile: &str, action: ContactAction) -> CommandResult {
    let (_profile, client, _events) = open(profile).await?;
    let contacts = match action {
        ContactAction::Link => {
            println!("{}", client.contact_link().await?);
            return Ok(());
        }
        ContactAction::Handle => {
            let handle = client.create_handle().await?;
            println!("{}\nGive it to one person: it adds you once, until {}.", handle.name, handle.expires_at);
            return Ok(());
        }
        ContactAction::Add { target } => add(&client, &target).await?,
        ContactAction::Remove { person } => client.remove_contact(&person_of(&client, &person).await?).await?,
        ContactAction::Block { person } => client.block(&person_of(&client, &person).await?).await?,
    };
    print(&contacts);
    Ok(())
}

/// Adds a contact link, a friend name, or a person met in a room. A name that starts with `@` is a
/// friend name; another one is a friend name when nobody met carries it.
async fn add(client: &Client, target: &str) -> Result<Vec<Contact>, Box<dyn std::error::Error>> {
    if target.contains("/contact#") {
        return Ok(client.add_contact_link(target).await?);
    }
    if target.trim_start().starts_with('@') {
        return Ok(client.claim_handle(target).await?);
    }
    match person_of(client, target).await {
        Ok(person) => Ok(client.add_contact(&person).await?),
        Err(_) if HandleName::parse(target).is_some() => Ok(client.claim_handle(target).await?),
        Err(error) => Err(error),
    }
}

/// The person a name or person id names, among contacts and the people met in rooms.
pub async fn person_of(client: &Client, wanted: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut found: Vec<(String, String)> = client.contacts().await.into_iter().map(|contact| (contact.person_id, contact.name)).collect();
    for room in client.rooms().await {
        found.extend(room.members.into_iter().filter_map(|member| member.person_id.map(|person| (person, member.name))));
    }
    found.sort();
    found.dedup_by(|a, b| a.0 == b.0);
    let lowered = wanted.to_lowercase();
    let matches: Vec<&(String, String)> =
        found.iter().filter(|(person, name)| person == wanted || name.to_lowercase() == lowered).collect();
    match matches.as_slice() {
        [(person, _)] => Ok(person.clone()),
        [] => Err(format!("nobody named {} is a contact or shares a room with this profile", text::line(wanted)).into()),
        _ => Err(format!("several people are named {}: give the person id", text::line(wanted)).into()),
    }
}
