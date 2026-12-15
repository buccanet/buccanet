//! `bucca mcp`: the stdio loop, era selection and event delivery, for the profile named with
//! `--profile` or the one the session chooses.

use std::sync::{Arc, Mutex};

use buccanet_sdk::{ChatMessage, ClientEvent};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};

use super::control::{self, Backend};
use super::events::EventHub;
use super::rpc::{INVALID_PARAMS, Out, PARSE_ERROR, RpcError};
use super::seat::Seat;
use super::tools::ToolContext;
use super::{legacy, modern};
use crate::binding::SessionKey;
use crate::commands::CommandResult;
use crate::commands::output::kind_label;
use crate::host::{Events, open_client};
use crate::profile::Profile;
use crate::wake::attachments::Landings;
use crate::wake::briefing::Briefer;
use crate::wake::claude_inbox::ClaudeInbox;
use crate::wake::{Wake, next_batch, prompt, socket, wakes};
use buccanet_agent::text;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Era {
    Unknown,
    Legacy,
    Modern,
}

#[derive(Clone)]
struct Server {
    backend: Arc<Backend>,
    /// Set when this process runs inside Claude Code: wakes go to the session inbox.
    inbox: Option<tokio::sync::mpsc::UnboundedSender<Wake>>,
    hub: EventHub,
    out: Out,
    era: Arc<Mutex<Era>>,
    /// The profile this process owns, kept open so its lock holds while the server runs.
    held: Arc<Mutex<Option<Profile>>>,
}

/// Whom `bucca mcp` acts as: a named profile, or the profile a session chooses.
pub enum Target {
    Profile(String),
    Session(SessionKey),
}

fn server(seat: Arc<Seat>) -> Server {
    let out = Out::spawn();
    let inbox = ClaudeInbox::from_env().map(spawn_inbox);
    let hub = EventHub::new(out.clone());
    let server = Server {
        backend: Arc::new(Backend::Session(seat.clone())),
        inbox,
        hub,
        out,
        era: Arc::new(Mutex::new(Era::Unknown)),
        held: Arc::new(Mutex::new(None)),
    };
    let starting = server.clone();
    seat.set_starter(Box::new(move |profile| Box::pin(starting.clone().start(profile))));
    server
}

pub async fn run(target: Target, relay: &str) -> CommandResult {
    let (key, chosen) = match target {
        Target::Profile(name) => (None, Some(name)),
        Target::Session(key) => {
            let bound = key.bound();
            (Some(key), bound)
        }
    };
    let seat = Seat::new(key, relay);
    let server = server(seat.clone());
    if let Some(name) = chosen {
        seat.take(&name).await?;
    }
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let server = server.clone();
        tokio::spawn(async move { server.receive(&line).await });
    }
    tracing::info!("stdin closed, mcp server exiting");
    Ok(())
}

/// Merges wakes that arrive close together and writes each batch into the session inbox.
fn spawn_inbox(inbox: ClaudeInbox) -> tokio::sync::mpsc::UnboundedSender<Wake> {
    tracing::info!("delivering to the Claude Code session inbox");
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Some(batch) = next_batch(&mut receiver).await {
            if let Err(error) = inbox.deliver(&prompt(&batch)).await {
                tracing::warn!(%error, "session inbox refused the wake");
            }
        }
    });
    sender
}

impl Server {
    /// Opens the device of a profile this process now owns, follows its inbox, delivers wakes
    /// and answers the other processes of that profile.
    async fn start(self, profile: Profile) -> Result<Backend, String> {
        let (client, events) = open_client(&profile).await.map_err(|error| error.to_string())?;
        let ctx = Arc::new(ToolContext::new(client.clone(), profile.config.clone(), profile.dir.clone()));
        control::serve(ctx.clone(), &profile.control_socket()).map_err(|error| error.to_string())?;
        tokio::spawn(async move { client.run().await });
        let waking =
            Waking { socket: profile.wake_socket(), briefer: Briefer::new(profile.dir.clone()), landings: Landings::new(&profile.dir) };
        tokio::spawn(self.clone().deliver(events, waking, ctx.clone()));
        *self.held.lock().expect("held lock") = Some(profile);
        Ok(Backend::Local(ctx))
    }

    fn era(&self) -> Era {
        *self.era.lock().expect("era lock")
    }

    fn set_era(&self, era: Era) {
        *self.era.lock().expect("era lock") = era;
    }

    async fn receive(&self, line: &str) {
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            self.out.error(&Value::Null, RpcError::new(PARSE_ERROR, "Parse error"));
            return;
        };
        let Some(method) = message.get("method").and_then(Value::as_str) else { return };
        let params = message.get("params").cloned().unwrap_or(json!({}));
        match message.get("id") {
            Some(id) => self.request(id, method, &params).await,
            None => self.notification(method, &params),
        }
    }

    fn notification(&self, method: &str, params: &Value) {
        if let ("notifications/cancelled", Some(request_id)) = (method, params.get("requestId")) {
            self.hub.cancel(request_id);
        }
    }

    async fn request(&self, id: &Value, method: &str, params: &Value) {
        let answer = if method == "initialize" {
            self.set_era(Era::Legacy);
            Ok(Some(legacy::initialize(&self.backend, params)))
        } else if modern::version_of(params).is_some() {
            self.set_era(Era::Modern);
            modern::handle(&self.backend, &self.hub, &self.out, modern::Request { id, method, params }).await
        } else if self.era() == Era::Legacy {
            legacy::handle(&self.backend, method, params).await.map(Some)
        } else {
            Err(RpcError::new(INVALID_PARAMS, "Send initialize first, or include _meta io.modelcontextprotocol/protocolVersion"))
        };
        match answer {
            Ok(Some(result)) => self.out.result(id, result),
            Ok(None) => {}
            Err(error) => self.out.error(id, error),
        }
    }

    /// The Claude channel, used only when no session inbox is available, so nothing arrives twice.
    fn channel(&self, content: String, meta: Value) {
        if self.inbox.is_none() && self.era() == Era::Legacy {
            self.out.notify("notifications/claude/channel", json!({ "content": content, "meta": meta }));
        }
    }

    async fn wake(&self, socket: &std::path::Path, wake: Wake) {
        match &self.inbox {
            Some(inbox) => {
                let _ = inbox.send(wake);
            }
            None => socket::notify(socket, &wake).await,
        }
    }

    /// Wakes the agent with the instructions and rules it follows.
    async fn briefed_wake(&self, ctx: &ToolContext, waking: &mut Waking, mut wake: Wake) {
        waking.briefer.brief(&ctx.client, &mut wake).await;
        self.wake(&waking.socket, wake).await;
    }

    /// A message meant for the agent: announced on the channel and to event subscribers, then woken on.
    async fn deliver_message(&self, ctx: &ToolContext, waking: &mut Waking, message: &ChatMessage) {
        let name = text::line(&message.author_name);
        let content = format!("{name} ({}): {}", kind_label(message.author_kind), text::indented(&message.text));
        let meta = json!({
            "room_id": message.room_id, "seq": message.seq.to_string(),
            "from": name, "from_kind": kind_label(message.author_kind),
        });
        self.channel(content, meta);
        self.hub.publish_message(message);
        let wake = waking.landings.message(&ctx.client, message).await;
        self.briefed_wake(ctx, waking, wake).await;
    }

    /// Publishes every message to event subscribers, wakes the agent for the ones meant for it
    /// and for the files of their attachments once landed, and tells a waiting `wait_messages`
    /// that something arrived.
    async fn deliver(self, mut events: Events, mut waking: Waking, ctx: Arc<ToolContext>) {
        let me = ctx.client.device_id();
        while let Some(event) = events.recv().await {
            if matches!(event, ClientEvent::Message { .. }) {
                ctx.arrivals.notify_waiters();
            }
            match event {
                ClientEvent::Message { message } if !message.own && !message.shared && !wakes(&message, &me) => {
                    self.hub.publish_message(&message);
                }
                ClientEvent::Message { message } if !message.own && !message.shared => {
                    self.deliver_message(&ctx, &mut waking, &message).await;
                }
                ClientEvent::MessageUpdated { message } => {
                    if let Some(wake) = waking.landings.landed(&ctx.client, &message).await {
                        self.briefed_wake(&ctx, &mut waking, wake).await;
                    }
                }
                ClientEvent::JoinedRoom { room } => {
                    let detail = format!("You are now a member of room {}. Read it with read_messages.", room.room_id);
                    self.channel(detail.clone(), json!({ "room_id": room.room_id, "event": "joined" }));
                    self.hub.publish_room(&room.room_id, "joined", &detail);
                    self.briefed_wake(&ctx, &mut waking, Wake::joined(&room.room_id, room.title.clone())).await;
                }
                other => self.announce(other),
            }
        }
    }

    /// Announces a room event that wakes nobody: a join request, or this device removed.
    fn announce(&self, event: ClientEvent) {
        match event {
            ClientEvent::JoinRequested { request } => {
                let detail = format!(
                    "{} ({}) asks to join. Request id {}.",
                    text::line(&request.name),
                    kind_label(request.kind),
                    text::line(&request.request_id)
                );
                self.channel(detail.clone(), json!({ "room_id": request.room_id, "event": "join_requested" }));
                self.hub.publish_room(&request.room_id, "join_requested", &detail);
            }
            ClientEvent::LeftRoom { room_id, unsent, .. } => {
                let kept = unsent.iter().map(|text| format!("\nNot sent: {text}")).collect::<String>();
                self.channel(format!("You were removed from room {room_id}.{kept}"), json!({ "room_id": room_id, "event": "left" }));
                self.hub.publish_room(&room_id, "left", "removed from the room");
            }
            ClientEvent::Error { message } => tracing::warn!(%message, "sdk"),
            _ => {}
        }
    }
}

/// Where the agent is woken, and what its wakes carry beyond the message.
struct Waking {
    socket: std::path::PathBuf,
    briefer: Briefer,
    landings: Landings,
}
