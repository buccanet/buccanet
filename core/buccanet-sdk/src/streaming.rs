//! The live stream: one connection follows every room in its current epoch and every join
//! request this device waits on; a room's next epoch is added as soon as this device reaches it.

use buccanet_protocol::api::{Subscribe, WatchRequest, codes};
use buccanet_protocol::log::{LogEntry, StreamRecord};
use buccanet_protocol::mailbox::WatchMailbox;
use futures::StreamExt;
use futures::channel::mpsc;
use futures::future::{Either, join, select};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::sse::SseBuffer;
use crate::time::sleep_ms;

const RECONNECT_MIN_MS: u64 = 1_000;
const RECONNECT_MAX_MS: u64 = 15_000;
/// The outbox loop looks again at least this often.
const OUTBOX_LOOK_AGAIN_MS: u64 = 30_000;

impl Client {
    /// Follows the device's rooms forever, reconnecting with backoff. Spawn it once per device.
    /// A dropped or unreachable connection shows as `Connection { live: false }` only: the next
    /// connection catches up from each room's last seq, so nothing is lost.
    pub async fn run(&self) {
        let mut delay = RECONNECT_MIN_MS;
        loop {
            match self.follow().await {
                Ok(()) => delay = RECONNECT_MIN_MS,
                Err(SdkError::Network(_)) => {}
                Err(error) if error.relay_code() == Some(codes::DEVICE_UNKNOWN) => {
                    self.inner.lock().await.stream_id = None;
                    self.host.on_event(ClientEvent::Connection { live: false });
                    self.host.on_event(ClientEvent::DeviceUnknown);
                    return;
                }
                Err(error) => self.host.on_event(ClientEvent::Error { message: format!("stream: {error}") }),
            }
            self.inner.lock().await.stream_id = None;
            self.host.on_event(ClientEvent::Connection { live: false });
            sleep_ms(delay).await;
            delay = (delay * 2).min(RECONNECT_MAX_MS);
        }
    }

    async fn follow(&self) -> Result<(), SdkError> {
        self.ready().await?;
        self.sync().await?;
        self.adopt_default_rules().await;
        self.welcome_owed().await;
        self.announce_profiles().await;
        if let Err(error) = self.announce_photos().await {
            tracing::warn!("photo: {error}");
        }
        if let Err(error) = self.ensure_mailbox().await {
            tracing::warn!("mailbox: {error}");
        }
        if let Err(error) = self.upkeep_wakes().await {
            tracing::warn!("wakes: {error}");
        }
        self.announce_cards().await;
        self.share_prefs().await;
        self.catch_up_admin_duties().await;
        self.catch_up_settings().await;
        let opened_with = self.inner.lock().await.everything();
        let response = self.relay.stream(&opened_with).await?;
        self.host.on_event(ClientEvent::Connection { live: true });
        let (wake, woken) = mpsc::unbounded();
        let (outbox, outbox_woken) = mpsc::unbounded();
        {
            let mut live = self.live.lock().expect("the live state lock");
            (live.wake, live.outbox) = (Some(wake), Some(outbox));
        }
        let records = Box::pin(self.read_stream(response, &opened_with));
        let background = Box::pin(join(self.keep_presence(woken), self.keep_outbox(outbox_woken)));
        let outcome = match select(records, background).await {
            Either::Left((outcome, _)) => outcome,
            Either::Right((_, records)) => records.await,
        };
        self.live.lock().expect("the live state lock").stream_closed();
        outcome
    }

    /// Sends the outbox while the stream is open: at once, whenever a message waits, and when a
    /// postponed one is due. Ends when the stream closes and drops its waker.
    async fn keep_outbox(&self, mut wake: mpsc::UnboundedReceiver<()>) {
        loop {
            self.flush_outbox().await;
            // A welcome the relay's pace or the network cut short goes out again while running.
            self.welcome_owed().await;
            let now = crate::time::now_ms();
            let wait = self.next_retry_ms().await.map_or(OUTBOX_LOOK_AGAIN_MS, |at| at.saturating_sub(now)).clamp(50, OUTBOX_LOOK_AGAIN_MS);
            if let Either::Right((None, _)) = select(Box::pin(sleep_ms(wait)), wake.next()).await {
                return;
            }
        }
    }

    async fn read_stream(&self, response: reqwest::Response, opened_with: &Subscribe) -> Result<(), SdkError> {
        let mut body = response.bytes_stream();
        let mut buffer = SseBuffer::default();
        while let Some(chunk) = body.next().await {
            let records = buffer.push(&chunk?).map_err(|_| SdkError::State("the relay sent an oversized stream record".into()))?;
            for record in records {
                let record: StreamRecord = serde_json::from_str(&record.data).map_err(|error| SdkError::State(error.to_string()))?;
                self.on_record(record, opened_with).await?;
            }
        }
        Ok(())
    }

    async fn on_record(&self, record: StreamRecord, opened_with: &Subscribe) -> Result<(), SdkError> {
        match record {
            StreamRecord::Opened { stream_id } => self.on_opened(stream_id, opened_with).await?,
            StreamRecord::Entry { room_id, entry } => self.on_live_entry(&room_id, entry).await?,
            StreamRecord::Request { request_id, status } => self.on_request_status(&request_id, status).await,
            StreamRecord::Signal { room_id, epoch, sealed } => self.on_signal(&room_id, epoch, &sealed).await,
            StreamRecord::Letter { mailbox_id, letter_id, sealed } => self.on_letter(&mailbox_id, &letter_id, &sealed).await,
            StreamRecord::Unknown => {}
        }
        Ok(())
    }

    /// Keeps the stream's id, then follows what this device added while the stream was opening:
    /// a room, an epoch, a join request or a mailbox added before the id arrived had no stream to
    /// join. Later additions find the id and join the stream themselves.
    async fn on_opened(&self, stream_id: String, opened_with: &Subscribe) -> Result<(), SdkError> {
        let missed = {
            let mut inner = self.inner.lock().await;
            inner.stream_id = Some(stream_id.clone());
            missed_since(opened_with, inner.everything())
        };
        if missed.rooms.is_empty() && missed.requests.is_empty() && missed.mailboxes.is_empty() {
            return Ok(());
        }
        self.relay.subscribe(&stream_id, &missed).await
    }

    /// Applies a live entry; an entry past a gap means this device missed some, so it syncs.
    async fn on_live_entry(&self, room_id: &str, entry: LogEntry) -> Result<(), SdkError> {
        let last = match self.inner.lock().await.state.rooms.get(room_id) {
            Some(room) => room.last_seq,
            None => return Ok(()),
        };
        if entry.seq > last + 1 {
            return self.sync().await;
        }
        self.ingest(room_id, vec![entry]).await;
        self.live.lock().expect("the live state lock").poke();
        Ok(())
    }

    /// Adds a room's current epoch to the open stream, after the room's last seq.
    pub(crate) async fn follow_room(&self, room_id: &str) -> Result<(), SdkError> {
        let (stream_id, read) = {
            let inner = self.inner.lock().await;
            let Some(stream_id) = inner.stream_id.clone() else { return Ok(()) };
            (stream_id, inner.room(room_id)?.unread())
        };
        self.relay.subscribe(&stream_id, &Subscribe { rooms: vec![read], ..Subscribe::default() }).await
    }

    /// Adds this person's mailbox to the open stream.
    pub(crate) async fn follow_mailbox(&self, watch: WatchMailbox) -> Result<(), SdkError> {
        let Some(stream_id) = self.inner.lock().await.stream_id.clone() else { return Ok(()) };
        self.relay.subscribe(&stream_id, &Subscribe { mailboxes: vec![watch], ..Subscribe::default() }).await
    }

    /// Adds a join request to the open stream.
    pub(crate) async fn follow_request(&self, watch: WatchRequest) -> Result<(), SdkError> {
        let Some(stream_id) = self.inner.lock().await.stream_id.clone() else { return Ok(()) };
        self.relay.subscribe(&stream_id, &Subscribe { requests: vec![watch], ..Subscribe::default() }).await
    }
}

impl Inner {
    /// Every room in its current epoch, every join request this device waits on, and its mailbox.
    fn everything(&self) -> Subscribe {
        let rooms = self.state.rooms.values().map(|room| room.unread()).collect();
        let requests =
            self.state.requests.iter().map(|own| WatchRequest { request_id: own.request_id.clone(), secret: own.secret.clone() }).collect();
        Subscribe { rooms, requests, mailboxes: self.mailbox_watch().into_iter().collect() }
    }
}

/// What `now` holds beyond what the stream opened with: new rooms, rooms in a later epoch, new
/// join requests and a new mailbox.
fn missed_since(opened_with: &Subscribe, now: Subscribe) -> Subscribe {
    let rooms = now
        .rooms
        .into_iter()
        .filter(|room| !opened_with.rooms.iter().any(|old| old.room_id == room.room_id && old.access.epoch == room.access.epoch))
        .collect();
    let requests =
        now.requests.into_iter().filter(|request| !opened_with.requests.iter().any(|old| old.request_id == request.request_id)).collect();
    let mailboxes =
        now.mailboxes.into_iter().filter(|mailbox| !opened_with.mailboxes.iter().any(|old| old.mailbox_id == mailbox.mailbox_id)).collect();
    Subscribe { rooms, requests, mailboxes }
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::{Access, ReadRoom};

    use super::*;

    fn room(room_id: &str, epoch: u64) -> ReadRoom {
        ReadRoom { room_id: room_id.into(), access: Access { epoch, access: vec![1] }, after: 3 }
    }

    fn request(request_id: &str) -> WatchRequest {
        WatchRequest { request_id: request_id.into(), secret: vec![2] }
    }

    #[test]
    fn what_was_added_while_the_stream_opened_is_followed_once() {
        let opened_with = Subscribe { rooms: vec![room("a", 1), room("b", 4)], requests: vec![request("r1")], mailboxes: Vec::new() };
        let now = Subscribe {
            rooms: vec![room("a", 1), room("b", 5), room("c", 0)],
            requests: vec![request("r1"), request("r2")],
            mailboxes: vec![WatchMailbox { mailbox_id: vec![9], secret: vec![8] }],
        };
        let missed = missed_since(&opened_with, now);
        let rooms: Vec<_> = missed.rooms.iter().map(|room| (room.room_id.as_str(), room.access.epoch)).collect();
        assert_eq!(rooms, [("b", 5), ("c", 0)]);
        assert_eq!(missed.requests.iter().map(|request| request.request_id.as_str()).collect::<Vec<_>>(), ["r2"]);
        assert_eq!(missed.mailboxes.len(), 1);
    }
}
