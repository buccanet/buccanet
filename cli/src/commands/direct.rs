//! `bucca dm`, `bucca add` and the invitations: direct chats with a person, contacts invited into
//! a room through their sealed mailboxes, and the invitations that wait for an answer.

use buccanet_sdk::Invitation;

use super::CommandResult;
use super::contacts::person_of;
use super::debug::{open, resolve_room};
use buccanet_agent::text;

fn describe(invitation: &Invitation) -> String {
    let what = match (&invitation.title, invitation.direct) {
        (_, true) => "a direct chat".to_string(),
        (Some(title), false) => format!("the room {}", text::line(title)),
        (None, false) => "a room".to_string(),
    };
    format!("{} invites you to {what} · {}", text::line(&invitation.name), invitation.letter_id)
}

/// Opens the direct chat with a contact, or with someone met in a room.
pub async fn dm(profile: &str, person: &str) -> CommandResult {
    let (_profile, client, _events) = open(profile).await?;
    let room = client.open_direct(&person_of(&client, person).await?).await?;
    println!("{}", room.room_id);
    Ok(())
}

/// Invites contacts into a room; each gets the invitation in its mailbox.
pub async fn add(profile: &str, room: &str, persons: &[String]) -> CommandResult {
    let (_profile, client, _events) = open(profile).await?;
    let room = resolve_room(&client, room).await?;
    let mut ids = Vec::new();
    for person in persons {
        ids.push(person_of(&client, person).await?);
    }
    client.invite_contacts(&room, &ids).await?;
    println!("Invited {} to {}.", persons.len(), text::short(&room, 8));
    Ok(())
}

pub async fn invitations(profile: &str) -> CommandResult {
    let (_profile, client, _events) = open(profile).await?;
    let invitations = client.invitations().await;
    if invitations.is_empty() {
        println!("No invitation waits.");
    }
    for invitation in &invitations {
        println!("{}", describe(invitation));
    }
    Ok(())
}

/// Accepts or declines an invitation, named by its letter id or by who sent it.
pub async fn answer(profile: &str, wanted: &str, accept: bool) -> CommandResult {
    let (_profile, client, _events) = open(profile).await?;
    let invitations = client.invitations().await;
    let lowered = wanted.to_lowercase();
    let matches: Vec<&Invitation> =
        invitations.iter().filter(|invitation| invitation.letter_id == wanted || invitation.name.to_lowercase() == lowered).collect();
    let [invitation] = matches.as_slice() else {
        return Err(format!("{} names no single invitation: see bucca invitations", text::line(wanted)).into());
    };
    if accept {
        client.accept_invitation(&invitation.letter_id).await?;
        println!("Asked to join. The room opens once the inviter's device lets you in.");
    } else {
        client.decline_invitation(&invitation.letter_id).await?;
        println!("Declined.");
    }
    Ok(())
}
