//! Terminal UI state: rooms, the selected conversation, the input line and what it means.

use std::cell::Cell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use buccanet_sdk::{Activity, ChatMessage, Client, ClientEvent, PendingJoin, RoomInfo};
use ratatui::buffer::Buffer;

use super::background::{Background, Update};
use super::editor::Editor;
use super::external::External;
use super::menu::{self, MenuItem, RoomContext};
use super::selection::{Panes, Selection};
use super::status::Status;
use crate::profile;
use buccanet_agent::text;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Rooms,
    Input,
}

pub struct App {
    pub client: Client,
    /// The network work that runs beside the UI loop.
    pub background: Background,
    /// Events asked to read the rooms again, or who waits to join; done once per loop turn.
    pub reload_wanted: bool,
    pub pending_wanted: bool,
    /// The first answer about who waits to join came in: later ones tell what is new.
    pub pending_known: bool,
    pub profile: String,
    pub rooms: Vec<RoomInfo>,
    pub selected: usize,
    pub messages: Vec<ChatMessage>,
    /// What the members of each room do now, by room then device.
    pub activity: HashMap<String, HashMap<String, Activity>>,
    /// The last key from the person, and whether it shows away for lack of one.
    pub last_input: Instant,
    pub away: bool,
    /// Who waits to join the rooms this device administers, as the relay last said.
    pub pending: Vec<PendingJoin>,
    pub input: Editor,
    pub focus: Focus,
    pub status: Status,
    pub live: bool,
    /// The newer `bucca` npm has, shown in the header until this copy is updated.
    pub newer: Option<String>,
    /// Device id of each local agent profile, so the UI can say which agents are yours.
    pub local_agents: HashMap<String, String>,
    pub quit: bool,
    /// Lines scrolled back from the newest message; 0 follows the conversation.
    pub scroll_back: usize,
    /// How far back the message view can go, measured by the last draw.
    pub scroll_limit: Cell<usize>,
    /// Rows the rooms and members lists are scrolled down by the wheel, and how far the members
    /// can go, measured by the last draw.
    pub rooms_scroll: usize,
    pub members_scroll: usize,
    pub members_limit: Cell<usize>,
    /// When Ctrl+C was pressed on an empty input; a second press soon after quits.
    quit_armed: Option<Instant>,
    /// The highlighted row of the command menu.
    pub picked: usize,
    /// A command that undoes something, asked once, and when: running it again soon confirms it.
    pending_confirm: Option<(String, Instant)>,
    /// Another program to hand the terminal to before the next draw, such as the editor.
    pub external: Option<External>,
    /// Where the last draw put each pane, the width of the input inside its borders, and how
    /// many of its rows it scrolled past to keep the cursor in view.
    pub panes: Cell<Panes>,
    pub input_width: Cell<u16>,
    pub input_offset: Cell<u16>,
    /// What the last draw showed, to copy a selection from.
    pub screen: Buffer,
    pub selection: Option<Selection>,
}

/// Messages of the open room kept on screen; older ones stay in `bucca read`.
const MESSAGES_SHOWN: u32 = 200;
/// How long a first Ctrl+C waits for the second one.
const QUIT_WINDOW: Duration = Duration::from_secs(2);
/// How long `/leave` or `/remove` waits to be run a second time.
const CONFIRM_WINDOW: Duration = Duration::from_secs(5);

fn local_agents() -> HashMap<String, String> {
    profile::list().into_iter().filter_map(|name| profile::read_config(&name).ok().map(|config| (config.device_id, name))).collect()
}

impl App {
    pub async fn new(client: Client, background: Background, profile: String) -> Self {
        let mut app = Self {
            client,
            background,
            reload_wanted: false,
            pending_wanted: false,
            pending_known: false,
            profile,
            rooms: Vec::new(),
            selected: 0,
            messages: Vec::new(),
            activity: HashMap::new(),
            last_input: Instant::now(),
            away: false,
            pending: Vec::new(),
            input: Editor::default(),
            focus: Focus::Input,
            status: Status::default(),
            live: false,
            newer: None,
            local_agents: local_agents(),
            quit: false,
            scroll_back: 0,
            scroll_limit: Cell::new(0),
            rooms_scroll: 0,
            members_scroll: 0,
            members_limit: Cell::new(0),
            quit_armed: None,
            picked: 0,
            pending_confirm: None,
            external: None,
            panes: Cell::new(Panes::default()),
            input_width: Cell::new(0),
            input_offset: Cell::new(0),
            screen: Buffer::default(),
            selection: None,
        };
        app.reload().await;
        app.request_pending();
        app
    }

    pub fn room(&self) -> Option<&RoomInfo> {
        self.rooms.get(self.selected)
    }

    /// The rooms this device administers, where someone may wait to join.
    fn admin_rooms(&self) -> Vec<String> {
        self.rooms.iter().filter(|room| room.admin).map(|room| room.room_id.clone()).collect()
    }

    /// Asks the relay who waits to join, beside the UI loop. Only the relay knows that a request
    /// was decided elsewhere: by another admin, by the automatic approval of an open room, or by
    /// `bucca approve`.
    pub fn request_pending(&self) {
        self.background.pending(self.admin_rooms());
    }

    /// Asks the relay who waits to join and waits for the answer, for the commands that act on it.
    pub async fn refresh_pending(&mut self) {
        let asked = self.admin_rooms();
        let answers = futures::future::join_all(asked.iter().map(|room| self.client.pending_requests(room))).await;
        let pending = answers.into_iter().collect::<Result<Vec<Vec<PendingJoin>>, _>>();
        self.on_update(Update::Pending(pending.map(|lists| lists.into_iter().flatten().collect()).map_err(|error| error.to_string())));
    }

    /// Takes what the network work brought back.
    pub fn on_update(&mut self, update: Update) {
        match update {
            Update::Pending(Ok(pending)) => {
                if self.pending_known {
                    self.tell_new_requests(&pending);
                }
                (self.pending, self.pending_known) = (pending, true);
            }
            Update::Pending(Err(error)) => self.status.notice(format!("Could not read who waits to join: {}", text::line(&error))),
            Update::Read(info) => {
                if let Some(slot) = self.rooms.iter_mut().find(|room| room.room_id == info.room_id) {
                    *slot = *info;
                }
            }
        }
    }

    fn tell_new_requests(&mut self, pending: &[PendingJoin]) {
        let new = pending.iter().find(|request| !self.pending.iter().any(|known| known.request_id == request.request_id));
        if let Some(request) = new {
            let room = self.room_title(&request.room_id);
            self.status.notice(format!("{} asks to join {room}. /approve or /reject to decide.", text::line(&request.name)));
        }
    }

    /// Reads the rooms again, and asks who waits to join, once for all the events of a loop turn.
    pub async fn settle(&mut self) {
        if std::mem::take(&mut self.reload_wanted) {
            self.reload().await;
        }
        if std::mem::take(&mut self.pending_wanted) {
            self.request_pending();
        }
    }

    /// The requests waiting to join the open room.
    pub fn pending_here(&self) -> Vec<&PendingJoin> {
        let room = self.room_id();
        self.pending.iter().filter(|request| Some(&request.room_id) == room.as_ref()).collect()
    }

    /// A room's title, or the start of its id when it has none.
    pub fn room_title(&self, room_id: &str) -> String {
        let title = self.rooms.iter().find(|room| room.room_id == room_id).and_then(|room| room.name());
        title.map_or_else(|| text::short(room_id, 8), |title| text::line(&title))
    }

    pub fn room_id(&self) -> Option<String> {
        self.room().map(|room| room.room_id.clone())
    }

    /// Re-reads rooms and the selected conversation from the SDK.
    pub async fn reload(&mut self) {
        let current = self.room_id();
        // The person's devices room is not a conversation: `/device` handles it.
        let mut rooms: Vec<RoomInfo> = self.client.rooms().await.into_iter().filter(|room| !room.devices).collect();
        rooms.sort_by(|a, b| b.last_seq.cmp(&a.last_seq).then(a.room_id.cmp(&b.room_id)));
        self.rooms = rooms;
        if let Some(current) = current {
            self.selected = self.rooms.iter().position(|room| room.room_id == current).unwrap_or(0);
        }
        self.selected = self.selected.min(self.rooms.len().saturating_sub(1));
        self.load_messages().await;
    }

    /// The open room's latest messages, with what still waits in its outbox after them.
    pub async fn load_messages(&mut self) {
        self.messages = match self.room_id() {
            Some(room) => {
                let mut shown = self.client.messages_page(&room, None, MESSAGES_SHOWN).await.map(|page| page.messages).unwrap_or_default();
                shown.extend(self.client.outbox(&room).await.unwrap_or_default());
                shown
            }
            None => Vec::new(),
        };
        self.mark_read_here();
    }

    /// Ctrl+C clears what is being typed; on an empty input it asks for a second press to quit.
    pub fn interrupt(&mut self) {
        if !self.input.is_empty() {
            self.input.clear();
            self.quit_armed = None;
            return;
        }
        if self.quit_armed.is_some_and(|at| at.elapsed() < QUIT_WINDOW) {
            self.quit = true;
            return;
        }
        self.quit_armed = Some(Instant::now());
        self.status.notice("Press Ctrl+C again to quit.");
    }

    /// True when `action` was asked within the confirmation window; otherwise remembers it.
    pub fn confirmed(&mut self, action: String) -> bool {
        let again = self.pending_confirm.take().is_some_and(|(asked, at)| asked == action && at.elapsed() < CONFIRM_WINDOW);
        if !again {
            self.pending_confirm = Some((action, Instant::now()));
        }
        again
    }

    /// The menu for what is typed; empty when the menu is closed.
    pub fn menu(&self) -> Vec<MenuItem> {
        let me = self.client.device_id();
        let members = self.room().map(|room| room.members.as_slice()).unwrap_or_default();
        let waiting: Vec<PendingJoin> = self.pending_here().into_iter().cloned().collect();
        menu::matching(self.input.text(), &RoomContext { members, waiting: &waiting, me: &me })
    }

    /// Moves the menu's highlight, wrapping at both ends.
    pub fn pick(&mut self, delta: isize) {
        let count = self.menu().len() as isize;
        if count > 0 {
            self.picked = (self.picked as isize + delta).rem_euclid(count) as usize;
        }
    }

    /// Writes the highlighted row into the input; true when that input is ready to run.
    pub fn complete(&mut self) -> Option<bool> {
        let item = self.menu().into_iter().nth(self.picked)?;
        self.input.set(item.fill);
        self.picked = 0;
        Some(item.runs)
    }

    /// Moves the message view: positive goes back in history, negative towards the newest.
    pub fn scroll(&mut self, lines: isize) {
        self.scroll_back = self.scroll_back.saturating_add_signed(lines).min(self.scroll_limit.get());
    }

    pub async fn select(&mut self, delta: isize) {
        if self.rooms.is_empty() {
            return;
        }
        let count = self.rooms.len() as isize;
        self.selected = ((self.selected as isize + delta).rem_euclid(count)) as usize;
        self.scroll_back = 0;
        self.load_messages().await;
    }

    pub async fn on_event(&mut self, event: ClientEvent) {
        match event {
            ClientEvent::Message { .. }
            | ClientEvent::MessagesRemoved { .. }
            | ClientEvent::Outgoing { .. }
            | ClientEvent::Delivery { .. }
            | ClientEvent::MessageUpdated { .. } => self.reload_wanted = true,
            ClientEvent::ChangeRefused { change, reason, .. } => {
                self.status.notice(format!("Your {change} did not go: {}", text::line(&reason)))
            }
            ClientEvent::Activity { room_id, activity } => self.on_activity(room_id, activity),
            ClientEvent::ListsUpdated { .. } | ClientEvent::Transfer { .. } | ClientEvent::ReactionReceived { .. } => {}
            ClientEvent::ContactsUpdated { contacts } => self.status.notice(format!("{} contacts.", contacts.len())),
            ClientEvent::DevicesUpdated { devices } => self.status.notice(format!("You have {} devices.", devices.len())),
            ClientEvent::Invited { .. } | ClientEvent::JoinRequested { .. } => self.on_request(event).await,
            ClientEvent::RoomUpdated { .. } => self.reload_wanted = true,
            ClientEvent::JoinedRoom { .. } | ClientEvent::LeftRoom { .. } => {
                self.local_agents = local_agents();
                (self.reload_wanted, self.pending_wanted) = (true, true);
            }
            ClientEvent::HistoryImported { count, shared_by, .. } => {
                self.status.notice(format!("{} shared {count} earlier messages.", text::line(&shared_by)));
                self.reload_wanted = true;
            }
            ClientEvent::JoinRejected { .. } => self.status.notice("Your join request was rejected."),
            ClientEvent::JoinClosed { request_id, .. } => self.pending.retain(|pending| pending.request_id != request_id),
            ClientEvent::Connection { live } => self.connection_changed(live),
            ClientEvent::Error { message } => self.status.error(text::line(&message)),
            ClientEvent::DeviceUnknown => self.status.error("The relay no longer knows this device: create a new profile."),
        }
    }

    /// An invitation, a device asking to join this person, or a member asking to join a room.
    async fn on_request(&mut self, event: ClientEvent) {
        match event {
            ClientEvent::Invited { invitation } => {
                let what = if invitation.direct { "a direct chat" } else { "a room" };
                self.status.notice(format!("{} invites you to {what}. /accept or /decline to answer.", text::line(&invitation.name)));
            }
            ClientEvent::JoinRequested { request } if request.code.is_some() => {
                let code = request.code.unwrap_or_default();
                self.status.notice(format!(
                    "{} asks to be one of your devices, code {code}. /device approve {code} if it shows the same.",
                    text::line(&request.name)
                ));
            }
            // The relay's answer tells whether it still waits, and the notice comes with it.
            ClientEvent::JoinRequested { .. } => self.pending_wanted = true,
            _ => {}
        }
    }

    /// A connection that comes back takes down the error line of its outage, unless something
    /// newer already replaced that line.
    fn connection_changed(&mut self, live: bool) {
        if live && !self.live {
            self.status.recovered();
        }
        self.live = live;
    }
}
