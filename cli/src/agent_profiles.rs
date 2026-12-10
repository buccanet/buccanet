//! The agent profiles a session can act as: the list it chooses from, a fresh profile named after
//! its task, and taking over a profile an earlier session used, with the rooms it is in.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use buccanet_sdk::{Client, ClientEvent, ClientHost, DeviceKind};
use serde::Serialize;
use serde_json::json;

use crate::binding::SessionKey;
use crate::commands::run::OWNER_PROFILE;
use crate::commands::setup::{NewProfile, create_profile};
use crate::mcp::control;
use crate::profile::{self, ProfileConfig};
use buccanet_agent::text;

/// How long a takeover waits for the process that held the profile to let it go.
const RELEASE_WAIT: Duration = Duration::from_secs(10);

/// The control call that asks the process holding a profile to let it go.
pub const RELEASE_TOOL: &str = "release_profile";

/// An agent profile on this machine, as a session choosing one sees it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub profile: String,
    pub name: String,
    pub rooms: Vec<String>,
    /// Seconds since the profile last changed.
    pub idle_seconds: Option<u64>,
    /// Whether a running process holds it.
    pub held: bool,
}

/// What a session picks: a profile an earlier session used, or a fresh one for its task.
pub enum Choice {
    Existing(String),
    Fresh(String),
}

/// Restores a device from its saved state without the lock, to read its rooms.
struct Reader;

impl ClientHost for Reader {
    fn on_event(&self, _: ClientEvent) {}
    fn save_state(&self, _: Vec<u8>) {}
}

async fn room_titles(name: &str) -> Vec<String> {
    let Some(client) = profile::read_state(name).ok().and_then(|state| Client::restore(&state, Arc::new(Reader)).ok()) else {
        return Vec::new();
    };
    let rooms = client.rooms().await;
    rooms.into_iter().map(|room| room.title.map_or_else(|| text::short(&room.room_id, 8), |title| text::line(&title))).collect()
}

fn held(name: &str) -> bool {
    profile::control_socket(name).is_ok_and(|socket| std::os::unix::net::UnixStream::connect(socket).is_ok())
}

fn idle_seconds(name: &str) -> Option<u64> {
    let changed = std::fs::metadata(profile::dir(name).ok()?.join("state.json")).ok()?.modified().ok()?;
    SystemTime::now().duration_since(changed).ok().map(|idle| idle.as_secs())
}

/// The agent profiles on this machine, the most recently active first.
pub async fn list() -> Vec<Summary> {
    let mut summaries = Vec::new();
    for name in profile::list() {
        let Ok(config) = profile::read_config(&name) else { continue };
        if config.kind != DeviceKind::Agent {
            continue;
        }
        let rooms = room_titles(&name).await;
        summaries.push(Summary { held: held(&name), idle_seconds: idle_seconds(&name), profile: name, name: config.name, rooms });
    }
    summaries.sort_by_key(|summary| summary.idle_seconds.unwrap_or(u64::MAX));
    summaries
}

/// One line per profile, for a session choosing one; `current` is the session's own.
pub fn describe(summaries: &[Summary], current: Option<&str>) -> Vec<String> {
    summaries
        .iter()
        .map(|summary| {
            let rooms = if summary.rooms.is_empty() { "no room".to_string() } else { summary.rooms.join(", ") };
            let idle = summary.idle_seconds.map_or_else(String::new, |seconds| format!(", idle {}", idle(seconds)));
            let state = match (current == Some(summary.profile.as_str()), summary.held) {
                (true, _) => ", yours",
                (false, true) => ", held by a running process",
                (false, false) => "",
            };
            format!("{} ({}): {rooms}{idle}{state}", summary.profile, text::line(&summary.name))
        })
        .collect()
}

fn idle(seconds: u64) -> String {
    match seconds {
        0..3600 => format!("{} min", seconds / 60),
        3600..86_400 => format!("{} h", seconds / 3600),
        _ => format!("{} days", seconds / 86_400),
    }
}

/// The name an agent takes for its task: lowercase words joined by dashes, then the letter of
/// its harness, such as `ocr-tosafot-c`.
pub fn agent_name(task: &str, suffix: &str) -> Result<String, String> {
    let words: Vec<String> =
        task.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_string).collect();
    let joined = words.join("-");
    let task = joined.strip_suffix(suffix).unwrap_or(&joined);
    match task.len() {
        2..=32 => Ok(format!("{task}{suffix}")),
        _ => Err("Name the task in 2 to 32 letters or digits, such as ocr-tosafot.".to_string()),
    }
}

/// Binds the session to the profile it chose and returns that profile.
pub async fn choose(key: &SessionKey, choice: Choice, relay: &str) -> Result<String, String> {
    let name = match choice {
        Choice::Existing(name) => take_over(&name).await?,
        Choice::Fresh(task) => fresh(key, &task, relay).await?,
    };
    key.bind(&name).map_err(|error| error.to_string())?;
    Ok(name)
}

async fn fresh(key: &SessionKey, task: &str, relay: &str) -> Result<String, String> {
    let name = agent_name(task, &key.suffix())?;
    if profile::exists(&name) {
        return Err(format!(
            "A profile named {name} exists already: take it over with use_profile {{\"profile\": \"{name}\"}}, or name another task."
        ));
    }
    let owner = profile::exists(OWNER_PROFILE).then_some(OWNER_PROFILE);
    let spec = NewProfile { profile: &name, display: &name, kind: DeviceKind::Agent, relay, owner_profile: owner };
    create_profile(spec).await.map_err(|error| error.to_string())?;
    Ok(name)
}

/// Takes an existing agent profile, asking the process that holds it to let it go first.
async fn take_over(name: &str) -> Result<String, String> {
    let config: ProfileConfig = profile::read_config(name).map_err(|error| error.to_string())?;
    if config.kind != DeviceKind::Agent {
        return Err(format!("{name} is a person's profile; a session takes over agent profiles only."));
    }
    if held(name) {
        release(name).await?;
    }
    Ok(name.to_string())
}

/// Asks the process holding a profile to let it go, and waits until it has.
pub async fn release(name: &str) -> Result<(), String> {
    let socket = profile::control_socket(name).map_err(|error| error.to_string())?;
    let answer = control::forward(&socket, RELEASE_TOOL, &json!({})).await.map_err(|error| error.message)?;
    if answer.is_error {
        return Err(answer.text);
    }
    let lock = std::fs::File::open(profile::dir(name).map_err(|error| error.to_string())?.join("profile.lock"))
        .map_err(|error| error.to_string())?;
    let freed = tokio::time::timeout(RELEASE_WAIT, tokio::task::spawn_blocking(move || lock.lock())).await;
    match freed {
        Ok(Ok(Ok(()))) => Ok(()),
        _ => Err(format!("The process holding {name} did not let it go within {} seconds.", RELEASE_WAIT.as_secs())),
    }
}

#[cfg(test)]
mod tests {
    use super::agent_name;

    #[test]
    fn a_task_becomes_a_name_with_the_harness_letter() {
        assert_eq!(agent_name("OCR tosafot", "-c").unwrap(), "ocr-tosafot-c");
        assert_eq!(agent_name("  France Epargne  leads ", "-c").unwrap(), "france-epargne-leads-c");
        assert_eq!(agent_name("ocr-tosafot-c", "-c").unwrap(), "ocr-tosafot-c");
        assert_eq!(agent_name("grok_review", "-g").unwrap(), "grok-review-g");
        assert!(agent_name("x", "-c").is_err());
        assert!(agent_name("claude", "-c").is_ok());
    }
}
