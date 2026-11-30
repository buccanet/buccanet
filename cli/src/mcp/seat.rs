//! The profile a session's MCP server acts as. A session that has not chosen yet sees the agent
//! profiles of this machine (`list_profiles`) and takes one (`use_profile`): a fresh profile
//! named after its task, or one an earlier session used. Its other tools wait for that choice.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock, RwLock};

use serde_json::{Value, json};

use super::control::Backend;
use super::rpc::RpcError;
use super::tools::{ToolOutput, tool};
use crate::agent_profiles::{self, Choice};
use crate::binding::SessionKey;
use crate::profile::{self, Profile, ProfileError};
use buccanet_agent::text;

pub const LIST_PROFILES: &str = "list_profiles";
pub const USE_PROFILE: &str = "use_profile";

/// Starts following a profile this process now owns, and answers its tools.
pub type Starter = Box<dyn Fn(Profile) -> Pin<Box<dyn Future<Output = Result<Backend, String>> + Send>> + Send + Sync>;

pub struct Seat {
    /// The session that chooses; `None` for a server started on a named profile.
    pub key: Option<SessionKey>,
    relay: String,
    taken: RwLock<Option<(String, Arc<Backend>)>>,
    starter: OnceLock<Starter>,
}

pub fn definitions() -> Vec<Value> {
    vec![
        tool(
            LIST_PROFILES,
            "List the agent profiles on this machine: their name, their rooms, how long they have been idle, and whether a \
             running process holds them.",
            json!({}),
            &[],
        ),
        tool(
            USE_PROFILE,
            "Choose who you are in Buccanet, once per session. Pass `profile` to take over a profile an earlier session used \
             and continue in its rooms, or `task` to start a fresh profile named after your task, such as ocr-tosafot.",
            json!({
                "profile": { "type": "string", "description": "An agent profile from list_profiles" },
                "task": { "type": "string", "description": "Your task in a few words; your name becomes the task and your harness letter" },
            }),
            &[],
        ),
    ]
}

impl Seat {
    pub fn new(key: Option<SessionKey>, relay: &str) -> Arc<Self> {
        Arc::new(Self { key, relay: relay.to_string(), taken: RwLock::new(None), starter: OnceLock::new() })
    }

    pub fn set_starter(&self, starter: Starter) {
        let _ = self.starter.set(starter);
    }

    /// The profile chosen and the backend that serves it.
    pub fn taken(&self) -> Option<(String, Arc<Backend>)> {
        self.taken.read().expect("seat lock").clone()
    }

    pub async fn call(&self, name: &str, args: &Value) -> Result<ToolOutput, RpcError> {
        match name {
            LIST_PROFILES => Ok(list_profiles(self.taken().map(|(profile, _)| profile)).await),
            USE_PROFILE => Ok(self.use_profile(args).await),
            _ => match self.taken() {
                Some((_, backend)) => Box::pin(backend.call(name, args)).await,
                None => Ok(ToolOutput::failed(
                    "Choose who you are first: call list_profiles, then use_profile with a profile to take over or a task to start fresh.",
                )),
            },
        }
    }

    /// Opens the profile a session already chose, before any call.
    pub async fn take(&self, name: &str) -> Result<(), String> {
        let backend = match Profile::open(name) {
            Ok(profile) => {
                let starter = self.starter.get().ok_or("the seat has no starter")?;
                starter(profile).await?
            }
            Err(ProfileError::Locked(..)) => Backend::Remote(profile::control_socket(name).map_err(|error| error.to_string())?),
            Err(error) => return Err(error.to_string()),
        };
        *self.taken.write().expect("seat lock") = Some((name.to_string(), Arc::new(backend)));
        Ok(())
    }

    async fn use_profile(&self, args: &Value) -> ToolOutput {
        let Some(key) = &self.key else {
            return ToolOutput::failed("This server acts as the profile named with --profile.");
        };
        if let Some((profile, _)) = self.taken() {
            return ToolOutput::failed(format!("This session acts as {profile} already. Start a new session to act as another profile."));
        }
        let choice = match (args.get("profile").and_then(Value::as_str), args.get("task").and_then(Value::as_str)) {
            (Some(profile), None) => Choice::Existing(profile.to_string()),
            (None, Some(task)) => Choice::Fresh(task.to_string()),
            _ => return ToolOutput::failed("Pass either profile, to take one over, or task, to start fresh."),
        };
        let chosen = match agent_profiles::choose(key, choice, &self.relay).await {
            Ok(chosen) => chosen,
            Err(message) => return ToolOutput::failed(message),
        };
        if let Err(message) = self.take(&chosen).await {
            return ToolOutput::failed(message);
        }
        let display = profile::read_config(&chosen).map(|config| config.name).unwrap_or_else(|_| chosen.clone());
        ToolOutput::ok(
            format!("You are {} in Buccanet now. list_rooms shows the rooms you are in.", text::line(&display)),
            json!({ "profile": chosen, "name": display }),
        )
    }
}

async fn list_profiles(current: Option<String>) -> ToolOutput {
    let summaries = agent_profiles::list().await;
    if summaries.is_empty() {
        return ToolOutput::ok(
            "No agent profile on this machine yet: start one with use_profile and your task.",
            json!({ "profiles": [] }),
        );
    }
    let lines = agent_profiles::describe(&summaries, current.as_deref());
    ToolOutput::ok(lines.join("\n"), json!({ "profiles": summaries }))
}
