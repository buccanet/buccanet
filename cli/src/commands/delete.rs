//! `bucca delete`: deletes a profile's device. It leaves every room and its person, the relay
//! deletes what it holds under the device, and the profile's folder goes with its keys.

use super::CommandResult;
use super::debug::open;
use buccanet_agent::text;

/// What the deletion does, said before anything is deleted.
const WARNING: &str = "Deleting this profile's device leaves every room it is in, removes it from its person, or deletes the \
person's mailbox when it is the person's last device, has the relay delete what it holds under it, and deletes the profile's \
folder with its keys. A deleted device cannot be restored. Run again with --yes to delete it.";

pub async fn delete(profile: &str, confirmed: bool) -> CommandResult {
    if !confirmed {
        return Err(WARNING.into());
    }
    let (opened, client, _events) = open(profile).await?;
    let name = client.name();
    client.delete_this_device().await?;
    opened.remove()?;
    println!("{} is deleted: the relay refuses its token and holds nothing under device {}.", text::line(&name), client.device_id());
    Ok(())
}
