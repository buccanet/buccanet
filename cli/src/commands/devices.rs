//! `bucca device`: the devices of a profile's person. A device makes a link, the new device opens
//! it and shows a code, and the first device lets it in by that code.

use buccanet_sdk::{Client, PendingJoin};
use clap::Subcommand;

use super::CommandResult;
use super::debug::open;
use buccanet_agent::text;

#[derive(Debug, Subcommand)]
pub enum DeviceAction {
    /// Print a link that adds a new device to this person.
    Link,
    /// Join a person's devices from a link, on the new device; prints the code to check.
    Join { link: String },
    /// List this person's devices, and devices waiting to be let in.
    List,
    /// Let in the waiting device whose screen shows this code.
    Approve { code: String },
    /// Remove a device from this person, by name or device id.
    Unlink { device: String },
}

/// The devices asking to join this person's devices room.
async fn waiting(client: &Client) -> Result<Vec<PendingJoin>, Box<dyn std::error::Error>> {
    let rooms = client.rooms().await;
    let Some(room) = rooms.iter().find(|room| room.devices) else { return Ok(Vec::new()) };
    Ok(client.pending_requests(&room.room_id).await?)
}

pub async fn run(profile: &str, action: DeviceAction) -> CommandResult {
    let (_profile, client, _events) = open(profile).await?;
    match action {
        DeviceAction::Link => println!("{}", client.link_device().await?),
        DeviceAction::Join { link } => {
            let code = client.join_as_device(&link).await?;
            println!("Code {code}. Check that your other device shows it, then keep this one online: bucca tail -p {profile}");
        }
        DeviceAction::List => {
            for device in client.devices().await {
                let this = if device.this_device { " (this device)" } else { "" };
                println!("{} {}{this}", text::line(&device.name), device.device_id);
            }
            for request in waiting(&client).await? {
                println!("waiting: {} code {}", text::line(&request.name), request.code.unwrap_or_default());
            }
        }
        DeviceAction::Approve { code } => {
            let wanted: String = code.chars().filter(char::is_ascii_digit).collect();
            let found = waiting(&client)
                .await?
                .into_iter()
                .find(|request| request.code.as_deref().is_some_and(|known| known.replace(' ', "") == wanted));
            let request = found.ok_or("no waiting device shows this code")?;
            client.approve(&request.room_id, &request.request_id).await?;
            println!("{} is let in; it becomes a device of this person once it signs the roster.", text::line(&request.name));
        }
        DeviceAction::Unlink { device } => {
            let devices = client.devices().await;
            let found = devices.iter().find(|known| known.device_id == device || known.name.eq_ignore_ascii_case(&device));
            let device = found.ok_or("no device of this person has that name or id")?;
            client.unlink_device(&device.device_id).await?;
            println!("{} is no longer a device of this person.", text::line(&device.name));
        }
    }
    Ok(())
}
