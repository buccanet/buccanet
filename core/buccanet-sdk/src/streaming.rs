//! The live stream: one connection follows every room in its current epoch and every join
//! request this device waits on; a room's next epoch is added as soon as this device reaches it.

use buccanet_protocol::api::{Subscribe, WatchRequest};
use buccanet_protocol::log::{LogEntry, StreamRecord};
use buccanet_protocol::mailbox::WatchMailbox;
use futures::StreamExt;
use futures::channel::mpsc;
use futures::future::{Either, select};

use crate::client::Client;
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::sse::SseBuffer;
use crate::time::sleep_ms;

const RECONNECT_MIN_MS: u64 = 1_000;
const RECONNECT_MAX_MS: u64 = 15_000;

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
        self.announce_profiles().await;
        if let Err(error) = self.ensure_mailbox().await {
            tracing::warn!("mailbox: {error}");
        }
        self.announce_cards().await;
        self.catch_up_admin_duties().await;
        self.catch_up_settings().await;
        let response = self.relay.stream(&self.everything().await).await?;
        self.host.on_event(ClientEvent::Connection { live: true });
        let (wake, woken) = mpsc::unbounded();
        self.live.lock().expect("the live state lock").wake = Some(wake);
        let records = Box::pin(self.read_stream(response));
        let outcome = match select(records, Box::pin(self.keep_presence(woken))).await {
            Either::Left((outcome, _)) => outcome,
            Either::Right(((), records)) => records.await,
        };
        self.live.lock().expect("the live state lock").stream_closed();
        outcome
    }

    async fn read_stream(&self, response: reqwest::Response) -> Result<(), SdkError> {
        let mut body = response.bytes_stream();
        let mut buffer = SseBuffer::default();
        while let Some(chunk) = body.next().await {
            let records = buffer.push(&chunk?).map_err(|_| SdkError::State("the relay sent an oversized stream record".into()))?;
            for record in records {
                let record: StreamRecord = serde_json::from_str(&record.data).map_err(|error| SdkError::State(error.to_string()))?;
                self.on_record(record).await?;
            }
        }
        Ok(())
    }

    /// Every room in its current epoch, every join request this device waits on, and its mailbox.
    async fn everything(&self) -> Subscribe {
        let inner = self.inner.lock().await;
        let rooms = inner.state.rooms.values().map(|room| room.unread()).collect();
        let requests = inner
            .state
            .requests
            .iter()
            .map(|own| WatchRequest { request_id: own.request_id.clone(), secret: own.secret.clone() })
            .collect();
        Subscribe { rooms, requests, mailboxes: inner.mailbox_watch().into_iter().collect() }
    }

    async fn on_record(&self, record: StreamRecord) -> Result<(), SdkError> {
        match record {
            StreamRecord::Opened { stream_id } => self.inner.lock().await.stream_id = Some(stream_id),
            StreamRecord::Entry { room_id, entry } => self.on_live_entry(&room_id, entry).await?,
            StreamRecord::Request { request_id, status } => self.on_request_status(&request_id, status).await,
            StreamRecord::Signal { room_id, epoch, sealed } => self.on_signal(&room_id, epoch, &sealed).await,
            StreamRecord::Letter { mailbox_id, letter_id, sealed } => self.on_letter(&mailbox_id, &letter_id, &sealed).await,
            StreamRecord::Unknown => {}
        }
        Ok(())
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
