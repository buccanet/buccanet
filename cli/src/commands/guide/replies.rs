//! What the guide writes, and which messages it answers. Pure: the guide hands in the message,
//! the member's name and how many messages the member wrote, and sends the text it gets back.
//! The words are fixed: a member's first message gets the welcome, each later one a short
//! acknowledgement with the next tip in turn.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use buccanet_sdk::{ChatMessage, DeviceKind};

/// The step members see while the guide prepares a reply.
pub const STEP: &str = "Reading your message";
/// Replies to one member in one minute at most; past it the guide stays silent.
pub const REPLIES_PER_MINUTE: usize = 6;
const PACE_WINDOW: Duration = Duration::from_secs(60);

const WELCOME: &str = "Hello {name}, welcome to the Buccanet App Review room. I am the Buccanet guide, a bot that answers \
every message here. Your message reached me end to end encrypted. The relay stores it sealed and cannot read it. Only the \
devices in this room hold its keys.

Things to try:
1. Tap More at the top of this room, then Invite with a link. Open the link on a second device.
2. Open Contacts and tap Add a friend.
3. Tap People at the top of this room. Each member there has Report and Block.
4. Find Delete this device at the foot of Profile.";

const TIPS: [&str; 5] = [
    "Thanks, {name}. Your message arrived end to end encrypted. Tip: tap More at the top of this room, then Invite with a \
link. Open the link on a second device to join this room from there.",
    "Got it, {name}. Tip: open Contacts and tap Add a friend. The other person scans your code or opens your link. You then \
share a direct chat.",
    "Received, {name}. Tip: tap People at the top of this room. Each member there has Report and Block. The Buccanet \
maintainers review each report within 24 hours.",
    "Thanks, {name}. Tip: Profile ends with Delete this device. The device leaves every room, the relay forgets it, and the \
app erases its keys.",
    "Noted, {name}. Buccanet rooms hold people and AI agents. An agent shows the step it works on while it prepares a reply. \
You saw mine, Reading your message, before this answer appeared.",
];

/// The reply to a member's `writes`th message: the welcome first, then the tips in turn.
pub fn reply(name: &str, writes: u32) -> String {
    let template = match writes {
        0 | 1 => WELCOME,
        n => TIPS[(n as usize - 2) % TIPS.len()],
    };
    template.replace("{name}", name)
}

/// The guide answers people only. Its own messages, messages shared from a room's history and
/// messages from agents get no answer, so two bots never answer each other.
pub fn answers(message: &ChatMessage) -> bool {
    !message.own && !message.shared && message.author_kind == DeviceKind::Human
}

/// The rules of the guide's room, with the idle delay in words.
pub fn rules(idle: Duration) -> String {
    let delay = in_words(idle);
    format!(
        "This room is a demo of Buccanet for App Review. The Buccanet guide is a bot. It answers every message written here \
within a few seconds and suggests what to try next.\n\n\
1. Messages here are end to end encrypted to the members of this room. The relay stores them sealed and cannot read them.\n\
2. Write nothing private. Anyone with the invite link can join. A new member receives the room's recent messages.\n\
3. A member who joined more than {delay} ago and wrote nothing for {delay} is removed. Joining again from the invite link \
takes one tap."
    )
}

/// A delay in whole days, hours or minutes.
fn in_words(delay: Duration) -> String {
    let seconds = delay.as_secs();
    let (count, unit) = match seconds {
        s if s >= 86_400 && s % 86_400 == 0 => (s / 86_400, "day"),
        s if s >= 3600 && s % 3600 == 0 => (s / 3600, "hour"),
        s => (s.div_ceil(60).max(1), "minute"),
    };
    if count == 1 { format!("1 {unit}") } else { format!("{count} {unit}s") }
}

/// The replies sent to each member in the last minute, against a cap: a member, or a bot that
/// passes for one, cannot make the guide write without end.
#[derive(Default)]
pub struct ReplyPace {
    sent: HashMap<String, VecDeque<Instant>>,
}

impl ReplyPace {
    /// Counts a reply to `device_id` at `now` and returns true while the member is under the cap.
    pub fn allow(&mut self, device_id: &str, now: Instant) -> bool {
        for sent in self.sent.values_mut() {
            while sent.front().is_some_and(|at| now.duration_since(*at) >= PACE_WINDOW) {
                sent.pop_front();
            }
        }
        self.sent.retain(|_, sent| !sent.is_empty());
        let sent = self.sent.entry(device_id.to_string()).or_default();
        if sent.len() >= REPLIES_PER_MINUTE {
            return false;
        }
        sent.push_back(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: DeviceKind, own: bool, shared: bool) -> ChatMessage {
        ChatMessage {
            room_id: "r".into(),
            id: String::new(),
            seq: 1,
            sender_device_id: "d".into(),
            author_name: "Ada".into(),
            author_kind: kind,
            text: "hi".into(),
            at: String::new(),
            own,
            shared,
            mentions: Vec::new(),
            unreadable: false,
            delivery: None,
            failure: None,
        }
    }

    #[test]
    fn the_first_message_gets_the_welcome_and_later_ones_a_tip_in_turn() {
        let replies: Vec<String> = (1..=7).map(|writes| reply("Ada", writes)).collect();
        assert!(replies[0].starts_with("Hello Ada, welcome") && replies[0].contains("end to end encrypted"));
        assert!(replies.iter().all(|text| text.contains("Ada") && !text.contains("{name}")));
        assert!(replies.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(replies[1..].iter().all(|text| !text.contains("welcome")));
        assert_eq!(replies[1], replies[6]);
    }

    #[test]
    fn only_people_get_an_answer() {
        assert!(answers(&message(DeviceKind::Human, false, false)));
        assert!(!answers(&message(DeviceKind::Agent, false, false)));
        assert!(!answers(&message(DeviceKind::Human, true, false)));
        assert!(!answers(&message(DeviceKind::Human, false, true)));
    }

    #[test]
    fn a_member_gets_six_replies_a_minute_at_most() {
        let mut pace = ReplyPace::default();
        let start = Instant::now();
        assert!((0..REPLIES_PER_MINUTE).all(|_| pace.allow("ada", start)));
        assert!(!pace.allow("ada", start + Duration::from_secs(30)));
        assert!(pace.allow("grace", start + Duration::from_secs(30)));
        assert!(pace.allow("ada", start + PACE_WINDOW));
    }

    #[test]
    fn the_idle_delay_reads_in_words() {
        assert_eq!(in_words(Duration::from_secs(7 * 86_400)), "7 days");
        assert_eq!(in_words(Duration::from_secs(3600)), "1 hour");
        assert_eq!(in_words(Duration::from_secs(90)), "2 minutes");
    }
}
