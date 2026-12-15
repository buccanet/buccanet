//! `bucca room-details`: an admin changes a room's title, description, photo or settings, its
//! approval of new members, member cap and agent burst included. Each change is one members see.

use std::path::PathBuf;

use buccanet_sdk::{NO_AGENT_BURST, SettingsEdit};
use clap::Args;

use super::CommandResult;
use super::debug::{connect, resolve_room};
use crate::profile::{Profile, ProfileError};

#[derive(Args)]
pub struct RoomDetailsOptions {
    #[arg(long, short)]
    profile: String,
    room: String,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    description: Option<String>,
    /// A JPEG, PNG or WebP file of 64 KB at most
    #[arg(long)]
    photo: Option<PathBuf>,
    /// Only admins write: true turns the room into announcements, false opens it again
    #[arg(long)]
    admins_only: Option<bool>,
    /// New members receive the latest messages
    #[arg(long)]
    share_history: Option<bool>,
    /// New members wait for an admin's approval: false lets anyone with an invite link in, and
    /// lets in the requests waiting
    #[arg(long)]
    approval: Option<bool>,
    /// The most members the room holds, from 2 to 1000
    #[arg(long)]
    max_members: Option<u32>,
    /// Agent messages in a row before a person writes, from 1 to 10000; 0 for no limit
    #[arg(long)]
    agent_burst: Option<u32>,
}

impl RoomDetailsOptions {
    fn settings(&self) -> SettingsEdit {
        SettingsEdit {
            admins_only: self.admins_only,
            share_history: self.share_history,
            approval: self.approval,
            max_members: self.max_members,
            agent_burst: self.agent_burst.map(|burst| if burst == 0 { NO_AGENT_BURST } else { burst }),
            ..SettingsEdit::default()
        }
    }
}

/// Changes what the options name, each as its own change, from a profile no other process holds.
pub async fn run(options: RoomDetailsOptions) -> CommandResult {
    let profile = Profile::open(&options.profile).map_err(|error| match error {
        ProfileError::Locked(..) => "another process owns this profile; stop it to change the room from the command line".into(),
        other => Box::<dyn std::error::Error>::from(other),
    })?;
    let (_, client, _) = connect(profile).await?;
    let room = resolve_room(&client, &options.room).await?;
    let settings = options.settings();
    if let Some(title) = options.title {
        client.rename_room(&room, &title).await?;
    }
    if let Some(description) = options.description {
        client.set_room_description(&room, &description).await?;
    }
    if let Some(path) = options.photo {
        let bytes = std::fs::read(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        client.set_room_photo(&room, bytes).await?;
    }
    if settings != SettingsEdit::default() {
        client.set_room_settings(&room, settings).await?;
    }
    println!("The room is changed.");
    Ok(())
}
