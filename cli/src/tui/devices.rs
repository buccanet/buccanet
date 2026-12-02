//! `/device` in the terminal UI: a link that adds a new device to the person, the devices it has,
//! letting a new device in by the code its screen shows, and unlinking one.

use super::app::App;
use buccanet_agent::text;

const USAGE: &str = "Use /device link, /device list, /device approve <code> or /device unlink <name>.";

pub async fn run(app: &mut App, rest: &str) -> Result<String, String> {
    let (action, target) = rest.split_once(' ').map_or((rest, ""), |(action, target)| (action, target.trim()));
    match action {
        "link" => link(app).await,
        "list" | "" => Ok(list(app).await),
        "approve" => approve(app, target).await,
        "unlink" => unlink(app, target).await,
        _ => Err(USAGE.into()),
    }
}

async fn link(app: &App) -> Result<String, String> {
    let link = app.client.link_device().await.map_err(|error| error.to_string())?;
    match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(link.clone())) {
        Ok(()) => Ok("Device link copied. Open it on the new device, then /device approve <the code it shows>.".into()),
        Err(_) => Ok(format!("Open this on the new device, then /device approve <the code it shows>: {link}")),
    }
}

async fn list(app: &App) -> String {
    let devices: Vec<String> = app
        .client
        .devices()
        .await
        .iter()
        .map(|device| format!("{}{}", text::line(&device.name), if device.this_device { " (this one)" } else { "" }))
        .collect();
    format!("Your devices: {}.", devices.join(", "))
}

async fn approve(app: &mut App, code: &str) -> Result<String, String> {
    let wanted: String = code.chars().filter(char::is_ascii_digit).collect();
    let rooms = app.client.rooms().await;
    let room = rooms.iter().find(|room| room.devices).ok_or("No device is waiting: /device link first.")?;
    let waiting = app.client.pending_requests(&room.room_id).await.map_err(|error| error.to_string())?;
    let shows = |known: &Option<String>| known.as_deref().is_some_and(|known| known.replace(' ', "") == wanted);
    let request = waiting.iter().find(|request| shows(&request.code)).ok_or("No waiting device shows this code.")?;
    app.client.approve(&request.room_id, &request.request_id).await.map_err(|error| error.to_string())?;
    Ok(format!("{} is let in and becomes one of your devices once it signs.", text::line(&request.name)))
}

async fn unlink(app: &mut App, name: &str) -> Result<String, String> {
    let devices = app.client.devices().await;
    let device = devices
        .iter()
        .find(|known| known.name.eq_ignore_ascii_case(name) && !known.this_device)
        .ok_or("No other device of yours has that name.")?;
    app.client.unlink_device(&device.device_id).await.map_err(|error| error.to_string())?;
    Ok(format!("{} is no longer one of your devices.", text::line(&device.name)))
}
