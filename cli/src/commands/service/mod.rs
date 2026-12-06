//! What the long running services of a room share: the door of the public room
//! (`bucca serve-public`) and the guide of the App Review room (`bucca serve-guide`). Each one
//! creates its profile on its first start, records its room in a ledger, waits longer after each
//! failed attempt, and removes the members who stay quiet. Both wake on the relay's stream and on
//! the next moment something falls due.

mod keeper;
pub mod ledger;

use std::time::Duration;

use buccanet_agent::text;
use buccanet_sdk::Client;

use super::CommandResult;
use super::setup::{NewProfile, create_profile};
use crate::profile;
use ledger::now_ms;

pub use keeper::{Keeper, Keeping};

/// The first wait after a failure.
pub const RETRY: Duration = Duration::from_secs(10);
/// The longest wait before trying again something that failed.
const BACKOFF_MAX: Duration = Duration::from_secs(600);

/// Creates the service's profile on its first start.
pub async fn ensure_profile(spec: NewProfile<'_>) -> CommandResult {
    if profile::exists(spec.profile) {
        return Ok(());
    }
    let name = spec.profile.to_string();
    let config = create_profile(spec).await?;
    println!("created the profile {name} as device {}", config.device_id);
    Ok(())
}

/// A duration written as a number and a unit: `30s`, `90m`, `24h`, `7d`.
pub fn parse_duration(value: &str) -> Result<Duration, String> {
    let split = value.find(|c: char| !c.is_ascii_digit()).unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number: u64 = number.parse().map_err(|_| format!("{value} is not a duration such as 30s, 90m, 24h or 7d"))?;
    let seconds = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return Err(format!("{value} needs a unit: s, m, h or d")),
    };
    Ok(Duration::from_secs(number * seconds))
}

/// The wait after a failure: [`RETRY`], doubled after each failure up to 10 minutes, back to
/// [`RETRY`] after a success.
pub struct Backoff {
    delay: Duration,
    until_ms: Option<i64>,
}

impl Default for Backoff {
    fn default() -> Self {
        Self { delay: RETRY, until_ms: None }
    }
}

impl Backoff {
    /// The moment the next attempt may start, or nothing when the last attempt succeeded.
    pub fn until_ms(&self) -> Option<i64> {
        self.until_ms
    }

    /// Records a failure and returns how long to wait before the next attempt.
    pub fn failed(&mut self) -> Duration {
        let delay = self.delay;
        self.until_ms = Some(now_ms() + delay.as_millis() as i64);
        self.delay = (delay * 2).min(BACKOFF_MAX);
        delay
    }

    pub fn succeeded(&mut self) {
        *self = Self::default();
    }
}

/// Sleeps until `at`, in milliseconds since the epoch, or for ever when nothing is due.
pub async fn sleep_until_ms(at: Option<i64>) {
    match at {
        Some(at) => tokio::time::sleep(Duration::from_millis(at.saturating_sub(now_ms()).max(0) as u64)).await,
        None => std::future::pending().await,
    }
}

/// Removes members from a room, each with the reason the log gives, and returns those removed.
async fn remove_members(client: &Client, room_id: &str, removals: &[(String, &str)]) -> Vec<String> {
    let mut removed = Vec::new();
    for (device_id, reason) in removals {
        let name = member_name(client, room_id, device_id).await;
        match client.remove_member(room_id, device_id).await {
            Ok(()) => {
                println!("removed {name} ({reason}, device {device_id})");
                removed.push(device_id.clone());
            }
            Err(error) => eprintln!("could not remove {name} (device {device_id}): {error}"),
        }
    }
    removed
}

async fn member_name(client: &Client, room_id: &str, device_id: &str) -> String {
    let room = client.room(room_id).await.ok();
    let member = room.and_then(|room| room.members.into_iter().find(|member| member.device_id == device_id));
    member.map_or_else(|| "a member".to_string(), |member| text::line(&member.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_double_the_wait_up_to_ten_minutes() {
        let mut backoff = Backoff::default();
        let waits: Vec<u64> = (0..9).map(|_| backoff.failed().as_secs()).collect();
        assert_eq!(waits, vec![10, 20, 40, 80, 160, 320, 600, 600, 600]);
        assert!(backoff.until_ms().is_some_and(|until| until > now_ms()));
        backoff.succeeded();
        assert!(backoff.until_ms().is_none() && backoff.failed() == RETRY);
    }

    #[test]
    fn durations_take_a_unit() {
        assert_eq!(parse_duration("90m"), Ok(Duration::from_secs(5400)));
        assert_eq!(parse_duration("7d"), Ok(Duration::from_secs(604_800)));
        assert!(parse_duration("12").is_err() && parse_duration("h").is_err() && parse_duration("3w").is_err());
    }
}
