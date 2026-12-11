//! What the tests on a real relay share: devices whose events reach the test, their streams, and
//! a watched path to the relay that counts the requests it refuses as conflicting.
#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use buccanet_sdk::{Client, ClientEvent, ClientHost, DeviceKind};
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// The start of the status line of an answer 409.
const CONFLICT: &[u8] = b"HTTP/1.1 409";

/// Hands every event to the test and keeps the last state the client saved.
pub struct Events {
    sender: UnboundedSender<ClientEvent>,
    pub saved: std::sync::Mutex<Vec<u8>>,
}

impl ClientHost for Events {
    fn on_event(&self, event: ClientEvent) {
        let _ = self.sender.unbounded_send(event);
    }

    fn save_state(&self, state: Vec<u8>) {
        *self.saved.lock().expect("the saved state") = state;
    }
}

pub fn relay() -> String {
    std::env::var("BUCCANET_TEST_RELAY").expect("BUCCANET_TEST_RELAY names a local relay")
}

pub fn events() -> (Arc<Events>, UnboundedReceiver<ClientEvent>) {
    let (sender, receiver) = unbounded();
    (Arc::new(Events { sender, saved: Default::default() }), receiver)
}

pub async fn device(name: &str, kind: DeviceKind) -> (Client, UnboundedReceiver<ClientEvent>) {
    device_at(&relay(), name, kind).await.0
}

/// A device on the relay at `url`, with the host that keeps its saved state.
pub async fn device_at(url: &str, name: &str, kind: DeviceKind) -> ((Client, UnboundedReceiver<ClientEvent>), Arc<Events>) {
    let (host, receiver) = events();
    let client = Client::register(url, name, kind, host.clone()).await.expect("the relay registers a device");
    ((client, receiver), host)
}

/// Follows a device's stream in the background until the test ends.
pub fn running(client: &Client) -> tokio::task::JoinHandle<()> {
    let client = client.clone();
    tokio::spawn(async move { client.run().await })
}

/// The first event `pick` takes, within 30 seconds.
pub async fn first<T>(events: &mut UnboundedReceiver<ClientEvent>, pick: impl FnMut(ClientEvent) -> Option<T>) -> T {
    within(events, Duration::from_secs(30), pick).await.expect("the event arrives within 30 seconds")
}

/// The first event `pick` takes within `wait`, or nothing.
pub async fn within<T>(
    events: &mut UnboundedReceiver<ClientEvent>,
    wait: Duration,
    mut pick: impl FnMut(ClientEvent) -> Option<T>,
) -> Option<T> {
    let found = async {
        loop {
            if let Some(found) = pick(events.next().await.expect("the client keeps running")) {
                return found;
            }
        }
    };
    tokio::time::timeout(wait, found).await.ok()
}

/// A path to the test relay that forwards every byte and counts the answers 409 on the way back.
pub struct Watched {
    pub url: String,
    conflicts: Arc<AtomicUsize>,
    /// While false, the path refuses connections and the open ones end, as a network that drops.
    online: tokio::sync::watch::Sender<bool>,
}

impl Watched {
    pub async fn start() -> Self {
        let target = relay().trim_start_matches("http://").trim_end_matches('/').to_string();
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a local port");
        let url = format!("http://{}", listener.local_addr().expect("the local address"));
        let conflicts = Arc::new(AtomicUsize::new(0));
        let counted = conflicts.clone();
        let (online, watch) = tokio::sync::watch::channel(true);
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                if !*watch.borrow() {
                    continue;
                }
                if let Ok(server) = TcpStream::connect(&target).await {
                    let mut until = watch.clone();
                    let path = forward(client, server, counted.clone());
                    tokio::spawn(async move {
                        tokio::select! {
                            () = path => {}
                            _ = until.wait_for(|online| !online) => {}
                        }
                    });
                }
            }
        });
        Self { url, conflicts, online }
    }

    /// Drops the network: open connections end and new ones are refused.
    pub fn cut(&self) {
        let _ = self.online.send(false);
    }

    /// Brings the network back.
    pub fn restore(&self) {
        let _ = self.online.send(true);
    }

    pub fn conflicts(&self) -> usize {
        self.conflicts.load(Ordering::SeqCst)
    }
}

/// Copies one connection both ways until either side closes it.
async fn forward(client: TcpStream, server: TcpStream, conflicts: Arc<AtomicUsize>) {
    let (mut client_read, mut client_write) = client.into_split();
    let (mut server_read, mut server_write) = server.into_split();
    let upstream = tokio::io::copy(&mut client_read, &mut server_write);
    let downstream = async {
        let mut chunk = [0u8; 16 * 1024];
        // The end of the last chunk, too short to hold a status line, which may continue in the next.
        let mut tail: Vec<u8> = Vec::new();
        while let Ok(read @ 1..) = server_read.read(&mut chunk).await {
            tail.extend_from_slice(&chunk[..read]);
            conflicts.fetch_add(tail.windows(CONFLICT.len()).filter(|window| *window == CONFLICT).count(), Ordering::SeqCst);
            tail.drain(..tail.len().saturating_sub(CONFLICT.len() - 1));
            if client_write.write_all(&chunk[..read]).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        _ = upstream => {}
        () = downstream => {}
    }
}
