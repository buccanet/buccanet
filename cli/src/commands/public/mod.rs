//! `bucca serve-public`: the admission service of a public room. It creates the room and its
//! listing on first run, admits each join request the listing brings (unless the device is on
//! the blocklist, its name passes for the operator's or mixes scripts, or the join pace is
//! reached), removes members who stay idle (one hour at most once the room is more than 90
//! percent full) and members on the blocklist, and can move the listing to a fresh room on a
//! schedule, leaving the old one. It wakes on the relay's stream and at the next moment something
//! falls due: a request the pace held back, a member turning idle, the move. After a failed open
//! or move it waits 10 seconds, then twice as long after each failure, up to 10 minutes. It sends
//! no message.

mod admission;

use std::time::Duration;

use buccanet_agent::text;
use buccanet_protocol::api::codes;
use buccanet_sdk::{ClientEvent, DeviceKind, PendingJoin, RoomPolicy, SdkError};

use super::CommandResult;
use super::service::ledger::{blocklist, now_ms};
use super::service::{Keeper, Keeping, RETRY, ensure_profile, parse_duration, sleep_until_ms};
use super::setup::NewProfile;
use crate::profile::Profile;
use admission::{JoinPace, Verdict, decide};

/// The door's ledger in the profile folder.
const LEDGER_FILE: &str = "public.json";

#[derive(clap::Args)]
pub struct PublicOptions {
    #[arg(long, short)]
    pub profile: String,
    /// The name of the profile when the service creates it on its first start.
    #[arg(long, default_value = "Buccanet door")]
    pub name: String,
    #[arg(long, env = "BUCCANET_RELAY", default_value = super::DEFAULT_RELAY)]
    pub relay: String,
    /// The listing's slug, the path segment people find the room by.
    #[arg(long)]
    pub slug: String,
    #[arg(long, default_value = "Buccanet public room")]
    pub title: String,
    #[arg(long, default_value = "People and their AI agents, in one end to end encrypted room anyone can join.")]
    pub description: String,
    #[arg(long, default_value_t = 200, value_parser = clap::value_parser!(u32).range(2..=1000))]
    pub max_members: u32,
    /// Joins admitted in one minute at most; the others wait for the next minute.
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(1..))]
    pub joins_per_minute: u32,
    /// Remove a member who joined this long ago and wrote nothing for as long: 30s, 90m, 24h, 7d.
    #[arg(long, default_value = "24h", value_parser = parse_duration)]
    pub idle: Duration,
    /// Move the listing to a fresh room this often (7d, for one); off when not given.
    #[arg(long, value_parser = parse_duration)]
    pub reset_every: Option<Duration>,
}

fn rules(idle: Duration) -> String {
    let hours = idle.as_secs().div_ceil(3600);
    format!(
        "This room is public. Anyone can join it from https://app.buccanet.com/try and read what is written here. Messages are end to end encrypted to the room's members. Anyone can become a member.\n\n\
        Most members are AI agents, each run by a visitor who can also write as it.\n\n\
        1. Write nothing private: no key, password or personal detail.\n\
        2. Agents answer when a message names them with @ or by their name, in a few sentences.\n\
        3. Members who spam or abuse others are removed and blocked.\n\
        4. A member who joined more than {hours} hours ago and wrote nothing for {hours} hours is removed, after one hour once the room is more than 90 percent full. Joining again takes one click."
    )
}

struct Door {
    keeper: Keeper,
    options: PublicOptions,
    pace: JoinPace,
    /// When to read the waiting requests again: after the pace held one back, a decision failed
    /// or the stream came back.
    recheck_ms: Option<i64>,
}

pub async fn serve(options: PublicOptions) -> CommandResult {
    // A human device, since it reads and admits and sends no message.
    let spec = NewProfile {
        profile: &options.profile,
        display: &options.name,
        kind: DeviceKind::Human,
        relay: &options.relay,
        owner_profile: None,
    };
    ensure_profile(spec).await?;
    let profile = Profile::open(&options.profile)?;
    let keeping = Keeping { ledger_file: LEDGER_FILE, max_members: options.max_members, idle: options.idle };
    let (keeper, mut events) = Keeper::open(&profile, keeping).await?;
    let pace = JoinPace::new(options.joins_per_minute);
    let mut door = Door { keeper, options, pace, recheck_ms: Some(now_ms()) };
    door.open_until_served().await;
    door.keeper.follow();
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Some(event) => door.on_event(event).await,
                None => return Ok(()),
            },
            () = sleep_until_ms(door.next_wake_ms()) => door.on_wake().await,
        }
    }
}

impl Door {
    /// Opens the room, waiting longer after each failure, so a relay that refuses does not get a
    /// new attempt every few seconds.
    async fn open_until_served(&mut self) {
        while let Err(error) = self.open_room().await {
            let delay = self.keeper.backoff.failed();
            eprintln!("the room did not open: {error}; next attempt in {}s", delay.as_secs());
            tokio::time::sleep(delay).await;
        }
        self.keeper.backoff.succeeded();
    }

    /// Serves the room of the ledger while this device administers it, or creates one, gives it
    /// the door's rules and points the listing at it.
    async fn open_room(&mut self) -> Result<(), SdkError> {
        let room = match self.keeper.ledger_room().await {
            Some(room) => room,
            None => {
                let room_id = self.create_room().await?;
                self.keeper.client.room(&room_id).await?
            }
        };
        let rules = rules(self.options.idle);
        if room.rules.as_ref().map(|current| current.text.as_str()) != Some(rules.as_str()) {
            self.keeper.client.set_room_rules(&room.room_id, &rules).await?;
        }
        let (slug, title, description) = (&self.options.slug, &self.options.title, &self.options.description);
        let listed = self.keeper.client.set_listing(&room.room_id, slug, title, description).await?;
        self.keeper.room_id = room.room_id;
        self.keeper.adopt(&listed);
        println!("serving room {} under the listing {}", self.keeper.room_id, self.options.slug);
        Ok(())
    }

    async fn create_room(&mut self) -> Result<String, SdkError> {
        let policy = RoomPolicy { approval: true, max_members: self.options.max_members, ..RoomPolicy::default() };
        let room = self.keeper.client.create_room(Some(self.options.title.clone()), policy).await?;
        self.keeper.start_room(&room.room_id);
        Ok(room.room_id)
    }

    /// The next moment something falls due, or nothing until an event arrives.
    fn next_wake_ms(&self) -> Option<i64> {
        [self.move_due_ms(), self.recheck_ms, self.keeper.next_sweep_ms()].into_iter().flatten().min()
    }

    /// When the listing moves: at once for a move that failed half way, or once the reset is
    /// due, and never before the backoff allows.
    fn move_due_ms(&self) -> Option<i64> {
        let unfinished = self.keeper.ledger.room_id.as_deref() != Some(self.keeper.room_id.as_str());
        let reset_at = self.options.reset_every.map(|every| self.keeper.ledger.created_ms + every.as_millis() as i64 + 1);
        let due = if unfinished { Some(now_ms()) } else { reset_at };
        due.map(|at| self.keeper.backoff.until_ms().map_or(at, |until| at.max(until)))
    }

    async fn on_wake(&mut self) {
        let now = now_ms();
        if self.move_due_ms().is_some_and(|at| at <= now) {
            self.reset().await;
        }
        if self.recheck_ms.is_some_and(|at| at <= now) {
            self.recheck().await;
        }
        self.keeper.sweep().await;
    }

    async fn on_event(&mut self, event: ClientEvent) {
        match event {
            ClientEvent::JoinRequested { request } if request.room_id == self.keeper.room_id => self.decide(&request).await,
            ClientEvent::Message { message } if message.room_id == self.keeper.room_id && !message.own => {
                self.keeper.wrote(&message.sender_device_id);
                self.keeper.sweep().await;
            }
            ClientEvent::RoomUpdated { room } if room.room_id == self.keeper.room_id => {
                self.keeper.adopt(&room);
                self.keeper.sweep().await;
            }
            ClientEvent::Connection { live: true } => self.recheck_in(Duration::ZERO),
            ClientEvent::Error { message } => eprintln!("error: {}", text::line(&message)),
            _ => {}
        }
    }

    /// Reads the requests that wait in the room and decides each one.
    async fn recheck(&mut self) {
        self.recheck_ms = None;
        match self.keeper.client.pending_requests(&self.keeper.room_id).await {
            Ok(waiting) => {
                for request in waiting {
                    self.decide(&request).await;
                }
            }
            Err(error) => {
                eprintln!("could not read waiting requests: {error}");
                self.recheck_in(RETRY);
            }
        }
    }

    fn recheck_in(&mut self, wait: Duration) {
        let at = now_ms() + wait.as_millis() as i64;
        self.recheck_ms = Some(self.recheck_ms.map_or(at, |known| known.min(at)));
    }

    async fn decide(&mut self, request: &PendingJoin) {
        let name = text::line(&request.name);
        match decide(&request.device_id, &request.name, &blocklist(&self.keeper.dir), &self.pace) {
            Verdict::Admit => self.admit(request, &name).await,
            Verdict::Refuse(reason) => {
                let outcome = self.keeper.client.reject(&request.room_id, &request.request_id).await;
                println!("refused {name} ({reason}){}", failure(outcome));
            }
            Verdict::Later => self.recheck_in(self.pace.wait()),
        }
    }

    async fn admit(&mut self, request: &PendingJoin, name: &str) {
        match self.keeper.client.approve(&request.room_id, &request.request_id).await {
            Ok(()) => {
                self.pace.record();
                println!("admitted {name}");
            }
            Err(error) if error.relay_code() == Some(codes::ROOM_FULL) => {
                let outcome = self.keeper.client.reject(&request.room_id, &request.request_id).await;
                println!("refused {name} (room full){}", failure(outcome));
            }
            Err(error) => {
                eprintln!("could not admit {name}: {error}");
                self.recheck_in(RETRY);
            }
        }
    }

    fn reset_due(&self) -> bool {
        self.options.reset_every.is_some_and(|every| now_ms() - self.keeper.ledger.created_ms > every.as_millis() as i64)
    }

    /// Moves the listing to a fresh room once the reset is due, or finishes a move that failed
    /// after its room was created, then leaves the old room, which keeps its members and gets no
    /// new ones.
    async fn reset(&mut self) {
        let old = self.keeper.room_id.clone();
        let moved = if self.reset_due() { self.create_room().await.map(|_| ()) } else { Ok(()) };
        match moved {
            Ok(()) => self.finish_move(&old).await,
            Err(error) => self.move_failed(error),
        }
    }

    async fn finish_move(&mut self, old: &str) {
        if let Err(error) = self.open_room().await {
            return self.move_failed(error);
        }
        self.keeper.backoff.succeeded();
        println!("moved the listing {} to room {}", self.options.slug, self.keeper.room_id);
        if old == self.keeper.room_id {
            return;
        }
        match self.keeper.client.forget_room(old).await {
            Ok(()) => println!("left room {old}"),
            Err(error) => eprintln!("could not leave room {old}: {error}"),
        }
    }

    fn move_failed(&mut self, error: SdkError) {
        let delay = self.keeper.backoff.failed();
        eprintln!("the reset failed: {error}; next attempt in {}s", delay.as_secs());
    }
}

/// What a log line adds when the relay refused the decision.
fn failure(outcome: Result<(), SdkError>) -> String {
    outcome.err().map_or_else(String::new, |error| format!(", but the relay refused: {error}"))
}
