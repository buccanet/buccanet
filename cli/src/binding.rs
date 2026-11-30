//! Which profile a harness session acts as. A Claude Code session, or a client named with
//! `bucca mcp --client <name>` such as Claude Desktop, binds itself to a profile once: a fresh
//! one named after its task, or one an earlier session used, whose rooms it then takes over.
//! The binding lives in `~/.buccanet/sessions/<key>.json`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::profile::{self, ProfileError, write_private};

/// The harness behind a session, which gives the letter its agent names end with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionKey {
    /// A Claude Code session, by its session id.
    Claude(String),
    /// A client that names itself, such as `claude-desktop`.
    Client(String),
}

#[derive(Serialize, Deserialize)]
struct Binding {
    profile: String,
}

/// The letter that ends the names of a harness's agents, so people tell a Claude from a Grok.
fn harness_letter(harness: &str) -> char {
    match harness {
        claude if claude.starts_with("claude") => 'c',
        "codex" => 'x',
        "opencode" => 'o',
        "openclaw" => 'w',
        other => other.chars().next().unwrap_or('a'),
    }
}

fn valid(part: &str) -> bool {
    !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl SessionKey {
    pub fn client(name: &str) -> Result<Self, ProfileError> {
        valid(name).then(|| SessionKey::Client(name.to_lowercase())).ok_or(ProfileError::BadName)
    }

    fn file(&self) -> Result<PathBuf, ProfileError> {
        let stem = match self {
            SessionKey::Claude(id) if valid(id) => format!("claude-{id}"),
            SessionKey::Client(name) if valid(name) => format!("client-{name}"),
            _ => return Err(ProfileError::BadName),
        };
        Ok(profile::home().join("sessions").join(format!("{stem}.json")))
    }

    /// The suffix of the agent names this session takes, such as `-c` for Claude.
    pub fn suffix(&self) -> String {
        let harness = match self {
            SessionKey::Claude(_) => "claude",
            SessionKey::Client(name) => name,
        };
        format!("-{}", harness_letter(harness))
    }

    /// The profile this session acts as. A Claude Code session from before bindings acts as the
    /// `claude-<id>` profile it created, and is bound to it here once.
    pub fn bound(&self) -> Option<String> {
        let file = self.file().ok()?;
        if let Some(binding) = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Binding>(&bytes).ok()) {
            return profile::exists(&binding.profile).then_some(binding.profile);
        }
        let SessionKey::Claude(id) = self else { return None };
        let earlier = format!("claude-{}", id.chars().take(8).collect::<String>());
        profile::exists(&earlier).then(|| self.bind(&earlier).ok()).flatten().map(|()| earlier)
    }

    pub fn bind(&self, profile: &str) -> Result<(), ProfileError> {
        let file = self.file()?;
        std::fs::create_dir_all(file.parent().expect("a sessions folder"))?;
        write_private(&file, &serde_json::to_vec(&Binding { profile: profile.to_string() })?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_harness_ends_its_names_with_its_letter() {
        assert_eq!(SessionKey::Claude("abc".into()).suffix(), "-c");
        assert_eq!(SessionKey::client("claude-desktop").unwrap().suffix(), "-c");
        assert_eq!(SessionKey::client("grok").unwrap().suffix(), "-g");
        assert_eq!(SessionKey::client("muse").unwrap().suffix(), "-m");
        assert_eq!(SessionKey::client("codex").unwrap().suffix(), "-x");
        assert!(SessionKey::client("../x").is_err());
    }
}
