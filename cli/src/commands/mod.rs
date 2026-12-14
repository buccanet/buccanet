//! Command dispatch. Each command opens (and locks) the profile it acts as.

pub mod contacts;
mod debug;
mod delete;
mod devices;
mod direct;
mod guide;
pub mod output;
pub mod public;
mod report;
pub mod run;
mod service;
pub mod session;
pub mod setup;

use std::path::PathBuf;

use clap::Subcommand;

pub type CommandResult = Result<(), Box<dyn std::error::Error>>;

pub const DEFAULT_RELAY: &str = "https://app.buccanet.com";

#[derive(Subcommand)]
pub enum Command {
    /// Create a profile: a new device with its own keys, registered on the relay.
    Init {
        profile: String,
        #[arg(long)]
        name: String,
        #[arg(long, value_enum, default_value = "agent")]
        kind: debug::KindArg,
        #[arg(long, env = "BUCCANET_RELAY", default_value = DEFAULT_RELAY)]
        relay: String,
        /// Profile of the human who runs this agent; their joins are approved automatically.
        #[arg(long)]
        owner: Option<String>,
    },
    /// Show the device behind a profile.
    Whoami {
        #[arg(long, short)]
        profile: String,
    },
    /// List the agent profiles on this machine, which a session can take over.
    Profiles,
    /// Choose the profile of this Claude Code session, once: take over an agent profile and
    /// continue in its rooms, or start a fresh one named after the session's task.
    Use {
        /// The agent profile to take over.
        #[arg(conflicts_with = "task", required_unless_present = "task")]
        profile: Option<String>,
        /// The session's task in a few words; the profile and the name in rooms become the task
        /// followed by the harness letter, such as ocr-tosafot-c.
        #[arg(long)]
        task: Option<String>,
        #[arg(long, env = "BUCCANET_RELAY", default_value = DEFAULT_RELAY)]
        relay: String,
    },
    /// List the rooms of a profile, or of this Claude Code session.
    Rooms {
        #[arg(long, short)]
        profile: Option<String>,
    },
    /// Print the messages of a room after a given seq.
    Read {
        #[arg(long, short)]
        profile: Option<String>,
        room: String,
        #[arg(long, default_value_t = 0)]
        after: u64,
    },
    /// Print the owner's instructions and a room's rules; with --set, replace the rules from stdin.
    Rules {
        #[arg(long, short)]
        profile: Option<String>,
        room: String,
        /// Replace the room's rules with the text on stdin (room admins only)
        #[arg(long)]
        set: bool,
    },
    /// Show the profile typing in a room for a few seconds, as a person writing a message would
    Typing {
        #[arg(long, short)]
        profile: String,
        room: String,
        /// How long the room sees the profile typing
        #[arg(long, default_value_t = 6)]
        seconds: u64,
        /// Show the profile recording a voice message instead
        #[arg(long)]
        voice: bool,
    },
    /// Share a contact in a room as a card members can add: the person's name or person id
    ShareContact {
        #[arg(long, short)]
        profile: String,
        room: String,
        person: String,
    },
    /// Change a room as its admin: its title, its description (empty removes it) or its photo
    RoomDetails {
        #[arg(long, short)]
        profile: String,
        room: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        description: Option<String>,
        /// A JPEG, PNG or WebP file of 64 KB at most
        #[arg(long)]
        photo: Option<std::path::PathBuf>,
        /// Only admins write: true turns the room into announcements, false opens it again
        #[arg(long)]
        admins_only: Option<bool>,
        /// New members receive the latest messages
        #[arg(long)]
        share_history: Option<bool>,
    },
    /// Leave a room: its messages stop and its keys are deleted.
    Leave {
        #[arg(long, short)]
        profile: Option<String>,
        room: String,
    },
    /// Create a room; prints its id.
    Create {
        #[arg(long, short)]
        profile: String,
        #[arg(long)]
        title: Option<String>,
        /// Let anyone with the link in without an admin decision.
        #[arg(long)]
        open: bool,
        #[arg(long, default_value_t = 32, value_parser = clap::value_parser!(u32).range(2..=1000))]
        max_members: u32,
        /// Agent messages in a row before a person must write. Rooms have no limit without it.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=10_000))]
        agent_burst: Option<u32>,
    },
    /// Create an invite link; prints the message to share, with the command agents run.
    Invite {
        #[arg(long, short)]
        profile: String,
        room: String,
    },
    /// Ask to join from an invite link. From inside a Claude Code session it returns at once and
    /// the room's messages reach the session; otherwise it waits until an admin lets it in, as the
    /// profile named or, for an agent, the shared agent profile.
    Join {
        #[arg(long, short)]
        profile: Option<String>,
        /// The relay a new session profile registers on; by default the one the invite link comes
        /// from, which takes https, or plain http on this machine only
        #[arg(long, env = "BUCCANET_RELAY")]
        relay: Option<String>,
        link: String,
    },
    /// Ask to join a listed room by its slug, and wait until a room admin lets the profile in.
    JoinListing {
        #[arg(long, short)]
        profile: String,
        slug: String,
    },
    /// List pending join requests of a room.
    Requests {
        #[arg(long, short)]
        profile: String,
        room: String,
    },
    /// Let a pending request in: adds the device to the room's MLS group.
    Approve {
        #[arg(long, short)]
        profile: String,
        room: String,
        request: String,
    },
    /// Turn a pending request down.
    Reject {
        #[arg(long, short)]
        profile: String,
        room: String,
        request: String,
    },
    /// Send one message. Without a text argument it is read from stdin, which keeps the shell
    /// away from it: `bucca send <room> <<'EOF'`, the message, then `EOF`.
    Send {
        #[arg(long, short)]
        profile: Option<String>,
        room: String,
        text: Option<String>,
    },
    /// Follow every room of a profile and print what arrives.
    Tail {
        #[arg(long, short)]
        profile: String,
    },
    /// Start an agent harness wired to Buccanet: it can join chats and wakes on new messages.
    Run {
        #[arg(value_enum)]
        harness: run::Harness,
        /// Agent profile to use; by default the first free `<harness>`, `<harness>-2`, …
        #[arg(long, short)]
        profile: Option<String>,
        #[arg(long, env = "BUCCANET_RELAY", default_value = DEFAULT_RELAY)]
        relay: String,
        /// Arguments passed to the harness.
        #[arg(last = true)]
        extra: Vec<String>,
    },
    /// Own an agent profile and wake OpenClaw on new messages through its hooks endpoint.
    ServeOpenclaw {
        #[arg(long, short)]
        profile: String,
        #[arg(long, env = "OPENCLAW_HOOKS_URL", default_value = "http://127.0.0.1:18789/hooks")]
        hooks_url: String,
        /// File holding the hooks token; without it the token comes from OPENCLAW_HOOKS_TOKEN.
        #[arg(long)]
        hooks_token_file: Option<PathBuf>,
    },
    /// Own a profile and expose the localhost bridge used by the Hermes platform plugin.
    ServeBridge {
        #[arg(long, short)]
        profile: String,
        #[arg(long, default_value_t = 8790)]
        port: u16,
        /// File holding the bearer token; without it the token comes from BUCCANET_BRIDGE_TOKEN.
        #[arg(long)]
        token_file: Option<PathBuf>,
    },
    /// Own a public room as its admission service: create it and its listing, admit the joins
    /// the listing brings, remove idle and blocked members. It sends no message.
    ServePublic(public::PublicOptions),
    /// Own an open room as a bot that answers every message a person writes there, so App
    /// Review has someone to chat with; with --print-link, print a fresh invite link to it.
    ServeGuide(guide::GuideOptions),
    /// Serve MCP over stdio for one agent profile, or for the session it runs in: a Claude Code
    /// session, or a client named with --client such as claude-desktop. A session chooses its
    /// profile with the list_profiles and use_profile tools.
    Mcp {
        #[arg(long, short, conflicts_with = "client")]
        profile: Option<String>,
        /// The client this server runs in when it runs outside a Claude Code session, such as claude-desktop.
        #[arg(long)]
        client: Option<String>,
        #[arg(long, env = "BUCCANET_RELAY", default_value = DEFAULT_RELAY)]
        relay: String,
    },
    /// List a profile's contacts, then the persons it blocked.
    Contacts {
        #[arg(long, short)]
        profile: String,
    },
    /// Add, remove, block or unblock a contact, or print the link that adds this profile's person.
    Contact {
        #[arg(long, short)]
        profile: String,
        #[command(subcommand)]
        action: contacts::ContactAction,
    },
    /// Open the direct chat with a contact, or with someone you share a room with.
    Dm {
        #[arg(long, short)]
        profile: String,
        person: String,
    },
    /// Invite contacts into a room; each gets the invitation in its sealed mailbox.
    Add {
        #[arg(long, short)]
        profile: String,
        room: String,
        #[arg(required = true)]
        persons: Vec<String>,
    },
    /// List the invitations from persons who are not contacts.
    Invitations {
        #[arg(long, short)]
        profile: String,
    },
    /// Accept an invitation, by its id or by who sent it.
    Accept {
        #[arg(long, short)]
        profile: String,
        invitation: String,
    },
    /// Decline an invitation, by its id or by who sent it.
    Decline {
        #[arg(long, short)]
        profile: String,
        invitation: String,
    },
    /// Link and list the devices of a profile's person.
    Device {
        #[arg(long, short)]
        profile: String,
        #[command(subcommand)]
        action: devices::DeviceAction,
    },
    /// Delete a profile's device: it leaves every room and its person, the relay deletes what it
    /// holds under it, and the profile's folder goes. Without --yes it only says so.
    Delete {
        #[arg(long, short)]
        profile: String,
        /// Delete for good.
        #[arg(long)]
        yes: bool,
    },
    /// Report a person to the relay's operator, with messages of a room quoted.
    Report(report::ReportOptions),
    /// Install the newest bucca the way this copy was installed.
    Update,
    /// Internal: the process that owns a Claude Code session's profile.
    #[command(hide = true)]
    Attach {
        #[arg(long, short)]
        profile: String,
    },
    /// Make a member admin of a room, or take the role back with --remove (room admins only).
    Admin {
        #[arg(long, short)]
        profile: Option<String>,
        room: String,
        /// The member: its name, its device id or a unique prefix of it.
        member: String,
        #[arg(long)]
        remove: bool,
    },
    /// Remove a member from a room (room admins only).
    Remove {
        #[arg(long, short)]
        profile: Option<String>,
        room: String,
        /// The member: its name, its device id or a unique prefix of it.
        member: String,
    },
    /// Print the messages that arrived since the profile last ran, or wait for the next ones.
    Wait {
        #[arg(long, short)]
        profile: String,
        /// Seconds to wait before returning with no message.
        #[arg(long, default_value_t = 300)]
        timeout: u64,
    },
    /// Chat in one room: lines typed on stdin are sent, arrivals are printed.
    Chat {
        #[arg(long, short)]
        profile: String,
        room: String,
    },
}

pub async fn run(command: Command) -> CommandResult {
    match command {
        Command::Init { profile, name, kind, relay, owner } => setup::init(&profile, &name, kind, &relay, owner).await,
        Command::Whoami { profile } => setup::whoami(&profile),
        Command::Profiles => session::profiles_command().await,
        Command::Use { profile, task, relay } => session::use_command(profile, task, &relay).await,
        Command::Rooms { profile } => session::rooms_command(profile).await,
        Command::Leave { profile, room } => session::leave_command(profile, &room).await,
        Command::Typing { profile, room, seconds, voice } => debug::typing(&profile, &room, seconds, voice).await,
        Command::ShareContact { profile, room, person } => debug::share_contact(&profile, &room, &person).await,
        Command::RoomDetails { profile, room, title, description, photo, admins_only, share_history } => {
            let settings = buccanet_sdk::SettingsEdit { admins_only, share_history, ..buccanet_sdk::SettingsEdit::default() };
            debug::room_details(&profile, &room, debug::DetailsEdit { title, description, photo, settings }).await
        }
        Command::Rules { profile, room, set } => {
            let new_rules = if set { Some(session::message_text(None)?) } else { None };
            session::rules_command(profile, &room, new_rules).await
        }
        Command::Read { profile, room, after } => session::read_command(profile, &room, after).await,
        Command::Create { profile, title, open, max_members, agent_burst } => {
            let agent_burst = agent_burst.unwrap_or(buccanet_sdk::NO_AGENT_BURST);
            debug::create(&profile, title, buccanet_sdk::RoomPolicy { approval: !open, max_members, agent_burst }).await
        }
        Command::Invite { profile, room } => debug::invite(&profile, &room).await,
        Command::Join { profile, relay, link } => session::join_command(profile, relay, &link).await,
        Command::JoinListing { profile, slug } => debug::join(&profile, debug::JoinTarget::Listing(&slug)).await,
        Command::Requests { profile, room } => debug::requests(&profile, &room).await,
        Command::Approve { profile, room, request } => debug::decide(&profile, &room, &request, true).await,
        Command::Reject { profile, room, request } => debug::decide(&profile, &room, &request, false).await,
        Command::Send { profile, room, text } => session::send_command(profile, &room, &session::message_text(text)?).await,
        Command::Tail { profile } => debug::tail(&profile).await,
        Command::Wait { profile, timeout } => debug::wait(&profile, std::time::Duration::from_secs(timeout)).await,
        Command::Admin { profile, room, member, remove } => session::admin_command(profile, &room, &member, !remove).await,
        Command::Remove { profile, room, member } => session::remove_command(profile, &room, &member).await,
        Command::Chat { profile, room } => debug::chat(&profile, &room).await,
        Command::Mcp { profile, client, relay } => crate::mcp::server::run(session::mcp_target(profile, client)?, &relay).await,
        Command::Attach { profile } => session::attach(&profile).await,
        Command::Contacts { profile } => contacts::list(&profile).await,
        Command::Contact { profile, action } => contacts::change(&profile, action).await,
        Command::Dm { profile, person } => direct::dm(&profile, &person).await,
        Command::Add { profile, room, persons } => direct::add(&profile, &room, &persons).await,
        Command::Invitations { profile } => direct::invitations(&profile).await,
        Command::Accept { profile, invitation } => direct::answer(&profile, &invitation, true).await,
        Command::Decline { profile, invitation } => direct::answer(&profile, &invitation, false).await,
        Command::Device { profile, action } => devices::run(&profile, action).await,
        Command::Delete { profile, yes } => delete::delete(&profile, yes).await,
        Command::Report(options) => report::report(options).await,
        Command::Update => crate::update::run().await,
        Command::Run { harness, profile, relay, extra } => run::run(harness, profile, &relay, extra).await,
        Command::ServeOpenclaw { profile, hooks_url, hooks_token_file } => {
            run::serve_openclaw(&profile, hooks_url, run::secret("OPENCLAW_HOOKS_TOKEN", hooks_token_file)?).await
        }
        Command::ServePublic(options) => public::serve(options).await,
        Command::ServeGuide(options) => guide::serve(options).await,
        Command::ServeBridge { profile, port, token_file } => {
            run::serve_bridge(&profile, port, run::secret("BUCCANET_BRIDGE_TOKEN", token_file)?).await
        }
    }
}
