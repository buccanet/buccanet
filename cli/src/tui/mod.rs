//! `bucca` with no arguments: the developer's own chat client in the terminal.

mod app;
mod background;
mod commands;
mod contacts;
mod devices;
mod editor;
mod external;
mod keys;
mod menu;
mod presence;
mod selection;
mod status;
mod view;

use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, EventStream, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::terminal::supports_keyboard_enhancement;
use futures::StreamExt;

use crate::commands::{CommandResult, setup};
use crate::host::{Events, open_client};
use crate::profile::{self, Profile};
use app::App;

type Updates = tokio::sync::mpsc::UnboundedReceiver<background::Update>;

/// Takes the mouse (for the wheel and selection), pastes as one piece, and, where the terminal
/// can tell them apart, Shift+Enter from Enter.
fn capture_input() {
    let mut out = std::io::stdout();
    let _ = crossterm::execute!(out, EnableMouseCapture, EnableBracketedPaste);
    if supports_keyboard_enhancement().unwrap_or(false) {
        let _ = crossterm::execute!(out, PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES));
    }
}

/// Gives the terminal its own mouse, paste and keys back.
fn release_input() {
    let mut out = std::io::stdout();
    if supports_keyboard_enhancement().unwrap_or(false) {
        let _ = crossterm::execute!(out, PopKeyboardEnhancementFlags);
    }
    let _ = crossterm::execute!(out, DisableBracketedPaste, DisableMouseCapture);
}

/// Waits until `at`, so the UI draws again when the status line changes by itself; forever
/// when nothing is due.
async fn redraw_at(at: Option<std::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at.into()).await,
        None => std::future::pending().await,
    }
}

/// Opens the profile, creating it on first run, and starts following its rooms. The UI opens on
/// what the device stored: the follower catches up with the relay once it answers, so a relay
/// out of reach shows as `connecting`. The returned profile holds the lock: keep it for as long
/// as the UI runs.
async fn open_app(profile_name: &str, relay: &str) -> Result<(Profile, App, Events, Updates), Box<dyn std::error::Error>> {
    if !profile::exists(profile_name) {
        setup::onboard(profile_name, relay).await?;
    }
    let profile = Profile::open(profile_name)?;
    let (client, events) = open_client(&profile).await?;
    crate::mcp::control::serve_profile(&profile, &client)?;
    let follower = client.clone();
    tokio::spawn(async move { follower.run().await });
    let (background, updates) = background::Background::start(client.clone());
    let app = App::new(client, background, profile_name.to_string()).await;
    Ok((profile, app, events, updates))
}

pub async fn run(profile_name: &str, relay: &str) -> CommandResult {
    let (_profile, mut app, mut events, mut updates) = open_app(profile_name, relay).await?;
    let mut terminal = ratatui::try_init().map_err(|error| format!("the terminal UI needs an interactive terminal: {error}"))?;
    capture_input();
    let mut keys = EventStream::new();
    let mut update = Some(tokio::spawn(crate::update::newer()));
    let result = loop {
        match terminal.draw(|frame| view::draw(frame, &app)) {
            Ok(drawn) => app.screen = drawn.buffer.clone(),
            Err(error) => break Err(error.into()),
        }
        tokio::select! {
            Some(Ok(event)) = keys.next() => keys::on_terminal(&mut app, event).await,
            Some(event) = events.recv() => {
                app.on_event(event).await;
                // A burst of events reads the rooms once.
                while let Ok(event) = events.try_recv() {
                    app.on_event(event).await;
                }
            }
            Some(update) = updates.recv() => app.on_update(update),
            () = redraw_at(app.status.expires_at()) => {}
            () = redraw_at(app.away_at()) => app.went_idle(),
            Ok(newer) = async { update.as_mut().expect("guarded").await }, if update.is_some() => {
                update = None;
                app.newer = newer;
            }
        }
        app.settle().await;
        if let Some(request) = app.external.take() {
            drop(keys);
            external::run(&mut terminal, &mut app, request).await;
            keys = EventStream::new();
        }
        if app.quit {
            break Ok(());
        }
    };
    release_input();
    ratatui::restore();
    result
}
