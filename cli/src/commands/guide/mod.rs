//! `bucca serve-guide`: a bot that keeps an open room and answers every message a person writes
//! there, so App Review has someone to chat with. On its first start it creates its profile, an
//! agent device, then the room, which lets anyone with its invite link in, and gives it rules
//! that say a bot answers. Each start prints a fresh invite link. Before each reply it shows the
//! step it works on, as agents do. It removes members who stay quiet too long (one hour at most
//! once the room is more than 90 percent full). It wakes on the relay's stream and at the moment
//! the next member turns idle.

mod replies;

use std::time::{Duration, Instant};

use buccanet_agent::text;
use buccanet_sdk::{ChatMessage, ClientEvent, DeviceKind, RoomPolicy, SdkError};

use super::CommandResult;
use super::service::ledger::{Ledger, blocklist};
use super::service::{Keeper, Keeping, ensure_profile, parse_duration, sleep_until_ms};
use super::setup::NewProfile;
use crate::profile::{self, Profile};
use replies::{ReplyPace, STEP, answers, reply, rules};

/// The guide's ledger in the profile folder.
const LEDGER_FILE: &str = "guide.json";
/// How long members see the guide's step before its reply arrives.
const STEP_SHOWN: Duration = Duration::from_millis(1500);

#[derive(clap::Args)]
pub struct GuideOptions {
    #[arg(long, short)]
    pub profile: String,
    /// The name of the profile when the service creates it on its first start.
    #[arg(long, default_value = "Buccanet guide")]
    pub name: String,
    #[arg(long, env = "BUCCANET_RELAY", default_value = super::DEFAULT_RELAY)]
    pub relay: String,
    #[arg(long, default_value = "App Review")]
    pub title: String,
    #[arg(long, default_value_t = 200, value_parser = clap::value_parser!(u32).range(2..=1000))]
    pub max_members: u32,
    /// Remove a member who joined this long ago and wrote nothing for as long: 30s, 90m, 24h, 7d.
    #[arg(long, default_value = "7d", value_parser = parse_duration)]
    pub idle: Duration,
    /// Print a fresh invite link to the guide's room and stop. It works while the guide runs.
    #[arg(long)]
    pub print_link: bool,
}

struct Guide {
    keeper: Keeper,
    options: GuideOptions,
    pace: ReplyPace,
}

pub async fn serve(options: GuideOptions) -> CommandResult {
    if options.print_link {
        return print_link(&options.profile).await;
    }
    let spec = NewProfile {
        profile: &options.profile,
        display: &options.name,
        kind: DeviceKind::Agent,
        relay: &options.relay,
        owner_profile: None,
    };
    ensure_profile(spec).await?;
    let profile = Profile::open(&options.profile)?;
    let keeping = Keeping { ledger_file: LEDGER_FILE, max_members: options.max_members, idle: options.idle };
    let (keeper, mut events) = Keeper::open(&profile, keeping).await?;
    let mut guide = Guide { keeper, options, pace: ReplyPace::default() };
    guide.open_until_served().await;
    guide.keeper.follow();
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Some(event) => guide.on_event(event).await,
                None => return Ok(()),
            },
            () = sleep_until_ms(guide.keeper.next_sweep_ms()) => guide.keeper.sweep().await,
        }
    }
}

/// Prints a fresh invite link to the room the guide's ledger names. While the guide runs, the
/// link comes through the guide's process, which owns the profile.
async fn print_link(profile_name: &str) -> CommandResult {
    let ledger = Ledger::load(&profile::dir(profile_name)?.join(LEDGER_FILE))?;
    let room_id = ledger.room_id.ok_or("the guide has no room yet: start it once with bucca serve-guide")?;
    println!("{}", super::debug::invite_link(profile_name, &room_id).await?);
    Ok(())
}

impl Guide {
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
    /// the guide's rules and prints a fresh invite link.
    async fn open_room(&mut self) -> Result<(), SdkError> {
        let mut room = match self.keeper.ledger_room().await {
            Some(room) => room,
            None => {
                let room_id = self.create_room().await?;
                self.keeper.client.room(&room_id).await?
            }
        };
        let rules = rules(self.options.idle);
        if room.rules.as_ref().map(|current| current.text.as_str()) != Some(rules.as_str()) {
            room = self.keeper.client.set_room_rules(&room.room_id, &rules).await?;
        }
        self.keeper.room_id = room.room_id.clone();
        self.keeper.adopt(&room);
        println!("serving room {}", self.keeper.room_id);
        match self.keeper.client.create_invite(&self.keeper.room_id).await {
            Ok(link) => println!("invite link: {link}"),
            Err(error) => eprintln!("could not create an invite link: {error}"),
        }
        Ok(())
    }

    /// Creates the room open: anyone with its invite link comes in without an admin decision.
    async fn create_room(&mut self) -> Result<String, SdkError> {
        let policy = RoomPolicy { approval: false, max_members: self.options.max_members, ..RoomPolicy::default() };
        let room = self.keeper.client.create_room(Some(self.options.title.clone()), policy).await?;
        self.keeper.start_room(&room.room_id);
        Ok(room.room_id)
    }

    async fn on_event(&mut self, event: ClientEvent) {
        match event {
            ClientEvent::Message { message } if message.room_id == self.keeper.room_id && !message.own => self.on_message(&message).await,
            ClientEvent::RoomUpdated { room } if room.room_id == self.keeper.room_id => {
                self.keeper.adopt(&room);
                self.keeper.sweep().await;
            }
            ClientEvent::Error { message } => eprintln!("error: {}", text::line(&message)),
            _ => {}
        }
    }

    /// Records the message, then answers it when a person wrote it, the member is not on the
    /// blocklist and the member is under the reply cap.
    async fn on_message(&mut self, message: &ChatMessage) {
        let writes = self.keeper.wrote(&message.sender_device_id);
        if blocklist(&self.keeper.dir).contains(&message.sender_device_id) {
            return self.keeper.sweep().await;
        }
        if !answers(message) {
            return;
        }
        let name = text::line(&message.author_name);
        if !self.pace.allow(&message.sender_device_id, Instant::now()) {
            println!("held back a reply to {name}: over {} replies a minute", replies::REPLIES_PER_MINUTE);
            return;
        }
        self.answer(&name, writes).await;
    }

    /// Shows the step, then sends the reply and shows the guide done.
    async fn answer(&self, name: &str, writes: u32) {
        let (client, room_id) = (&self.keeper.client, self.keeper.room_id.as_str());
        if let Err(error) = client.set_step(room_id, STEP).await {
            eprintln!("could not show the step: {error}");
        }
        tokio::time::sleep(STEP_SHOWN).await;
        match client.send_text(room_id, &reply(name, writes)).await {
            Ok(_) => println!("answered {name} (message {writes})"),
            Err(error) => eprintln!("could not answer {name}: {error}"),
        }
        if let Err(error) = client.set_working(room_id, false).await {
            eprintln!("could not show the guide done: {error}");
        }
    }
}
