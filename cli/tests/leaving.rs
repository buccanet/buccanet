//! The only admin of a room leaves from the terminal by naming who takes over, on a real relay.
//! Start a local relay, then run
//! `BUCCANET_TEST_RELAY=http://127.0.0.1:8758 cargo test -p buccanet-cli --test leaving -- --ignored`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;

use buccanet_sdk::{Client, ClientEvent, ClientHost, DeviceKind};

struct Quiet;

impl ClientHost for Quiet {
    fn on_event(&self, _event: ClientEvent) {}

    fn save_state(&self, _state: Vec<u8>) {}
}

/// A Buccanet home of the test's own under the package's `.tmp`, deleted when the test ends.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn bucca(home: &Path, relay: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bucca"))
        .args(args)
        .env("BUCCANET_HOME", home)
        .env("BUCCANET_RELAY", relay)
        .env("BUCCANET_AUTO_UPDATE", "0")
        .env_remove("CLAUDE_CODE_SESSION_ID")
        .output()
        .unwrap()
}

/// What `bucca` printed, once it succeeded.
fn printed(output: Output) -> String {
    let text = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(output.status.success(), "bucca failed: {text}{}", String::from_utf8_lossy(&output.stderr));
    text
}

#[tokio::test]
#[ignore = "needs a local relay named by BUCCANET_TEST_RELAY"]
async fn the_only_admin_leaves_by_naming_who_takes_over() {
    let relay = std::env::var("BUCCANET_TEST_RELAY").expect("BUCCANET_TEST_RELAY names a local relay");
    let home = Home(Path::new(env!("CARGO_MANIFEST_DIR")).join(".tmp").join(format!("l{}", uuid::Uuid::new_v4().simple())));
    let run = |args: &[&str]| bucca(&home.0, &relay, args);
    printed(run(&["init", "ada", "--name", "Ada", "--kind", "human"]));
    let room = printed(run(&["create", "-p", "ada", "--title", "Crew"])).trim().to_string();
    let invite = printed(run(&["invite", "-p", "ada", &room]));
    let link = invite.split_whitespace().find(|word| word.contains("/join/")).expect("the invite holds a link");

    let bob = Client::register(&relay, "Bob", DeviceKind::Human, Arc::new(Quiet)).await.unwrap();
    let pending = bob.join(link).await.unwrap();
    printed(run(&["approve", "-p", "ada", &room, &pending.request_id]));
    // Bob takes his Welcome and introduces himself, his person card included.
    bob.sync().await.unwrap();
    bob.sync().await.unwrap();

    let refused = run(&["leave", "-p", "ada", &room]);
    let said = format!("{}{}", String::from_utf8_lossy(&refused.stdout), String::from_utf8_lossy(&refused.stderr));
    assert!(!refused.status.success(), "the only admin cannot just leave");
    assert!(said.contains("--successor") && said.contains(&format!("Bob (device {})", bob.device_id())), "the refusal names Bob: {said}");
    assert!(!run(&["leave", "-p", "ada", &room, "--successor", "Nobody"]).status.success(), "a successor must be a member");

    assert!(printed(run(&["leave", "-p", "ada", &room, "--successor", "bob"])).contains("You left the room."));
    assert!(!printed(run(&["rooms", "-p", "ada"])).contains(&room), "Ada is out");
    bob.sync().await.unwrap();
    let info = bob.room(&room).await.unwrap();
    assert!(info.admin, "Bob administers the room");
    assert!(info.members.iter().all(|member| member.device_id == bob.device_id()), "Bob is the one member left");
}
