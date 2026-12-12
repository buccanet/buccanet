//! The terminal UI's network work. The UI loop only reads what the device holds, so a key, a
//! room switch or a sent message never waits for the relay: who waits to join, read receipts and
//! typing go out beside it, and their answers come back as updates the loop takes like events.

use buccanet_sdk::{Client, PendingJoin, RoomInfo};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;

/// What the network work brings back to the UI.
pub enum Update {
    /// Who waits to join the rooms this device administers, or why the relay did not say.
    Pending(Result<Vec<PendingJoin>, String>),
    /// A room as a read receipt left it.
    Read(Box<RoomInfo>),
}

pub struct Background {
    client: Client,
    updates: UnboundedSender<Update>,
    /// The room typed in and whether a message is being typed, which one task sends in order.
    typing: watch::Sender<Option<(String, bool)>>,
}

impl Background {
    pub fn start(client: Client) -> (Self, UnboundedReceiver<Update>) {
        let (updates, received) = unbounded_channel();
        let (typing, mut typed) = watch::channel(None::<(String, bool)>);
        let sender = client.clone();
        tokio::spawn(async move {
            while typed.changed().await.is_ok() {
                let latest = typed.borrow_and_update().clone();
                if let Some((room, active)) = latest {
                    let _ = sender.set_typing(&room, active).await;
                }
            }
        });
        (Self { client, updates, typing }, received)
    }

    /// Asks the relay who waits to join each of `rooms`, all at once.
    pub fn pending(&self, rooms: Vec<String>) {
        let (client, updates) = (self.client.clone(), self.updates.clone());
        tokio::spawn(async move {
            let asked = rooms.iter().map(|room| client.pending_requests(room));
            let answers = futures::future::join_all(asked).await;
            let pending = answers.into_iter().collect::<Result<Vec<Vec<PendingJoin>>, _>>();
            let pending = pending.map(|lists| lists.into_iter().flatten().collect()).map_err(|error| error.to_string());
            let _ = updates.send(Update::Pending(pending));
        });
    }

    /// Marks a room read up to `seq`.
    pub fn mark_read(&self, room: String, seq: u64) {
        let (client, updates) = (self.client.clone(), self.updates.clone());
        tokio::spawn(async move {
            if let Ok(info) = client.mark_read(&room, seq).await {
                let _ = updates.send(Update::Read(Box::new(info)));
            }
        });
    }

    /// Tells a room whether a message is being typed there.
    pub fn typing(&self, room: String, active: bool) {
        self.typing.send_replace(Some((room, active)));
    }
}
