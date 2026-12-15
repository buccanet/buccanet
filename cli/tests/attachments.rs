//! An agent in a Claude Code session receives a photo, a voice message and a PDF as files it can
//! open, on a real relay. The test plays the session: it holds the inbox socket Claude Code
//! hands its processes, and runs `bucca use` and `bucca join` the way the agent does. Start a
//! local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-cli --test attachments -- --ignored`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use buccanet_sdk::media_store::FileStore;
use buccanet_sdk::{AttachmentDraft, AttachmentKind, Client, ClientEvent, ClientHost, DeviceKind, RoomPolicy};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::UnixListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// What the sender's device reports, kept for the test.
struct Host(UnboundedSender<ClientEvent>);

impl ClientHost for Host {
    fn on_event(&self, event: ClientEvent) {
        let _ = self.0.send(event);
    }

    fn save_state(&self, _state: Vec<u8>) {}
}

/// A Claude Code session as `bucca` sees it: a home of its own, and an inbox the test reads.
struct Session {
    home: PathBuf,
    relay: String,
    inbox: UnboundedReceiver<String>,
}

impl Session {
    async fn start(relay: &str) -> Self {
        // Short, since Unix socket paths hold about a hundred bytes.
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join(".tmp").join(format!("a{}", &uuid::Uuid::new_v4().simple().to_string()[..8]));
        std::fs::create_dir_all(&home).unwrap();
        let listener = UnixListener::bind(home.join(format!("{}.sock", std::process::id()))).unwrap();
        let (sender, inbox) = unbounded_channel();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let mut lines = BufReader::new(stream).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let value: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
                    if let Some(content) = value["message"]["content"].as_str() {
                        let _ = sender.send(content.to_string());
                    }
                }
            }
        });
        Self { home, relay: relay.to_string(), inbox }
    }

    /// Runs `bucca` inside the session, and returns what it printed.
    fn bucca(&self, args: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_bucca"))
            .args(args)
            .env("BUCCANET_HOME", &self.home)
            .env("BUCCANET_RELAY", &self.relay)
            .env("BUCCANET_AUTO_UPDATE", "0")
            .env("CLAUDE_CODE_SESSION_ID", "attachments-test")
            .env("CLAUDE_CODE_MESSAGING_SOCKET", self.home.join(format!("{}.sock", std::process::id())))
            .env("CLAUDE_CODE_MESSAGING_TOKEN", "token")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).to_string();
        assert!(output.status.success(), "bucca {args:?}: {text}{}", String::from_utf8_lossy(&output.stderr));
        text
    }

    /// The prompts delivered until `done` holds for all of them, within a minute.
    async fn until(&mut self, done: impl Fn(&str) -> bool) -> String {
        let mut seen = String::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
        while !done(&seen) {
            let prompt = tokio::time::timeout_at(deadline, self.inbox.recv()).await.expect("the wake arrives within a minute");
            seen.push_str(&prompt.expect("the inbox stays open"));
        }
        seen
    }
}

/// Stops the process that owns the session's profile, named by its lock file, even when the
/// test fails, and deletes the session's home.
impl Drop for Session {
    fn drop(&mut self) {
        let profiles = std::fs::read_dir(self.home.join("profiles")).into_iter().flatten().filter_map(Result::ok);
        for lock in profiles {
            if let Ok(pid) = std::fs::read_to_string(lock.path().join("profile.lock")) {
                let _ = Command::new("kill").arg(pid.trim()).status();
            }
        }
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// The files a prompt names in the session's profiles, by extension.
fn files_in(prompt: &str, home: &Path) -> Vec<PathBuf> {
    let prefix = home.join("profiles").display().to_string();
    prompt.match_indices(&prefix).map(|(at, _)| PathBuf::from(prompt[at..].split(['"', ',', '\n', ' ']).next().unwrap())).collect()
}

fn draft(kind: AttachmentKind, mime: &str, name: Option<&str>, bytes: Vec<u8>) -> AttachmentDraft {
    AttachmentDraft { kind: Some(kind), mime: mime.into(), name: name.map(str::to_string), bytes, ..AttachmentDraft::default() }
}

/// `len` bytes after a format's signature, varied so a chunk out of place shows.
fn sample(signature: &[u8], len: usize) -> Vec<u8> {
    let mut bytes = signature.to_vec();
    bytes.extend((0..len).map(|n| (n * 7 % 251) as u8));
    bytes
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn an_agent_in_a_claude_session_opens_the_photo_voice_message_and_pdf_it_receives() {
    let relay = std::env::var("BUCCANET_TEST_RELAY").expect("BUCCANET_TEST_RELAY names a local relay");
    let mut session = Session::start(&relay).await;
    let (sender, mut events) = unbounded_channel();
    let ada = Client::register(&relay, "Ada", DeviceKind::Human, Arc::new(Host(sender))).await.unwrap();
    ada.set_media_store(Arc::new(FileStore::new(session.home.join("ada-media"))));
    let room = ada.create_room(Some("Files".into()), RoomPolicy { approval: true, ..RoomPolicy::default() }).await.unwrap().room_id;
    let link = ada.create_invite(&room).await.unwrap();
    let follower = ada.clone();
    tokio::spawn(async move { follower.run().await });

    session.bucca(&["use", "--task", "files"]);
    session.bucca(&["join", &link]);
    let request = loop {
        if let Some(ClientEvent::JoinRequested { request }) = events.recv().await {
            break request.request_id;
        }
    };
    ada.approve(&room, &request).await.unwrap();
    session.until(|seen| seen.contains("\"event\":\"joined\"")).await;

    let sent = [
        draft(AttachmentKind::Image, "image/png", None, sample(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A], 150_000)),
        draft(AttachmentKind::Voice, "audio/ogg", None, sample(b"OggS", 40_000)),
        draft(AttachmentKind::File, "application/pdf", Some("report.pdf"), sample(b"%PDF-1.7\n", 90_000)),
    ];
    for attachment in &sent {
        ada.queue_media(&room, "", vec![attachment.clone()], None).await.unwrap();
    }
    let home = session.home.clone();
    let seen = session.until(|seen| files_in(seen, &home).len() >= sent.len()).await;
    for (extension, attachment) in ["png", "ogg", "pdf"].into_iter().zip(&sent) {
        let file = files_in(&seen, &home).into_iter().find(|file| file.extension().is_some_and(|found| found == extension));
        let file = file.unwrap_or_else(|| panic!("no {extension} file in the wakes: {seen}"));
        assert_eq!(std::fs::read(&file).unwrap(), attachment.bytes, "{} holds the bytes sent", file.display());
    }
    let read = session.bucca(&["read", &room]);
    assert_eq!(files_in(&read, &home).len(), sent.len(), "bucca read names each file: {read}");
    assert!(read.contains("attached: image at ") && read.contains("attached: file report.pdf at "));
}
