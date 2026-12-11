//! Catching up: every room's log after the last seq processed, epoch by epoch with each epoch's
//! token, the join requests this device waits on, and the letters waiting in its mailbox. One
//! `sync` is all a device woken by a push runs.

use buccanet_protocol::api::{ReadRoom, Sync};
use buccanet_protocol::log::LogEntry;

use crate::client::Client;
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::processing::{Action, Outcome, apply_entry, left};

/// Rooms one sync request reads at most, as the relay allows.
const ROOMS_PER_SYNC: usize = 100;

impl Client {
    /// Takes the join requests approved meanwhile, then reads every room's log up to its end, the
    /// rooms just joined included: a commit ordered after a Welcome lands before this device sends there.
    /// Last, it reads the invitations waiting in the mailbox.
    pub async fn sync(&self) -> Result<(), SdkError> {
        self.check_requests().await?;
        loop {
            let reads: Vec<ReadRoom> = self.inner.lock().await.state.rooms.values().map(|room| room.unread()).collect();
            let mut read_any = false;
            for chunk in reads.chunks(ROOMS_PER_SYNC) {
                let page = self.relay.sync(&Sync { rooms: chunk.to_vec() }).await?;
                for room in page.rooms {
                    if room.gone {
                        self.expire(&room.room_id).await;
                        continue;
                    }
                    read_any |= !room.entries.is_empty();
                    self.ingest(&room.room_id, room.entries).await;
                }
            }
            if !read_any {
                break;
            }
        }
        self.settle_commits().await;
        self.check_mailbox().await
    }

    /// Applies entries of one room in seq order; replays are skipped.
    pub(crate) async fn ingest(&self, room_id: &str, entries: Vec<LogEntry>) {
        let mut outcome = Outcome::default();
        {
            let mut inner = self.inner.lock().await;
            for entry in entries {
                let applied = apply_entry(&mut inner, room_id, entry);
                outcome.events.extend(applied.events);
                outcome.actions.extend(applied.actions);
            }
            self.persist(&inner);
        }
        self.deliver(outcome).await;
        self.write_cold_pages().await;
    }

    /// Hands events to the host, then runs the actions they call for.
    pub(crate) async fn deliver(&self, outcome: Outcome) {
        let rooms_changed =
            outcome.events.iter().any(|event| matches!(event, ClientEvent::JoinedRoom { .. } | ClientEvent::LeftRoom { .. }));
        for event in outcome.events {
            self.forget_departed_activity(&event);
            self.host.on_event(event);
        }
        for action in outcome.actions {
            Box::pin(self.run_action(action)).await;
        }
        // A room joined gets a wake handle, and a room left gives its handle back.
        if rooms_changed && let Err(error) = Box::pin(self.upkeep_wakes()).await {
            tracing::warn!("wakes: {error}");
        }
    }

    /// Drops the activity of members that left a room, and of rooms this device left.
    fn forget_departed_activity(&self, event: &ClientEvent) {
        let mut live = self.live.lock().expect("the live state lock");
        match event {
            ClientEvent::RoomUpdated { room } => {
                let members: Vec<&str> = room.members.iter().map(|member| member.device_id.as_str()).collect();
                live.activities.keep_members(&room.room_id, &members);
            }
            ClientEvent::LeftRoom { room_id } => live.activities.keep_members(room_id, &[]),
            _ => {}
        }
    }

    async fn run_action(&self, action: Action) {
        let result = match &action {
            Action::Approve { room_id, request_id } => self.approve(room_id, request_id).await,
            Action::Remove { room_id, device_id } => self.remove_member(room_id, device_id).await,
            Action::RefreshRoom { room_id } => self.refresh_room(room_id).await.map(|_| ()),
            Action::AnnounceProfile { room_id } => self.announce_arrival(room_id).await,
            Action::AnnouncePhotos => self.announce_photos().await,
            Action::OpenRequests { room_id } => self.open_requests(room_id).await,
            Action::RegisterAdminKey { room_id, key } => self.register_admin_key(room_id, key.clone()).await,
            Action::AnnounceAdminKeys { room_id } => self.announce_admin_keys(room_id).await,
            Action::Follow { room_id } => self.follow_room(room_id).await,
            Action::Admitted { room_id, certificate } => self.admitted(room_id, Some(certificate.clone())).await,
            Action::Devices { room_id, sender, message } => self.on_devices_message(room_id, sender, message.clone()).await,
            Action::StoreChunk(received) => self.store_chunk(received).await,
            Action::KeepThumbnail { id, bytes } => self.keep_thumbnail(id, bytes).await,
            Action::ForgetMedia { ids } => self.forget_media(ids).await,
        };
        if let Err(error) = result {
            self.host.on_event(ClientEvent::Error { message: format!("{action:?} failed: {error}") });
        }
    }

    /// Introduces this device in a room it just joined: its profile, its card and its photo.
    async fn announce_arrival(&self, room_id: &str) -> Result<(), SdkError> {
        self.announce_profile(room_id).await?;
        self.announce_card(room_id).await?;
        self.announce_photo(room_id).await
    }

    /// A room whose part this device missed expired on the relay: it can no longer catch up.
    async fn expire(&self, room_id: &str) {
        let outcome = {
            let mut inner = self.inner.lock().await;
            let outcome = left(&mut inner, room_id);
            self.persist(&inner);
            outcome
        };
        let message = format!("room {room_id}: this device was away longer than the room keeps messages; ask to join it again");
        self.host.on_event(ClientEvent::Error { message });
        self.deliver(outcome).await;
    }
}
