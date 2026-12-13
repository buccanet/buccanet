# Wave 1 brief for the apps

The core part of wave 1 is on `main` of `buccanet` at commit `1ebb42d`. Each app moves its `vendor/buccanet` submodule there, regenerates its bindings, and builds the items below. `docs/SDK.md`, section "Messages in an app", describes the calls; `docs/PROTOCOL.md` has "Message ids" and signal item 8.

## Core calls now available

1. `queue_text(room, text)` returns the message at once with `delivery: pending`; `Outgoing { message }` events replace the message of the same id when sent or failed. `retry_message`, `discard_message`, `outbox(room)`.
2. `ChatMessage.id` (key every list by it), `delivery` (`pending`, `failed`, `sent`, `delivered`, `read`, none for others), `failure`. `Delivery { roomId, deliveredSeq, readSeq }` events move the ticks of own messages up to those seqs.
3. `MemberInfo.own` marks this person's devices. `ChatMessage.own` is true for every device of the person.
4. `rooms()` is sorted most recent first by `lastActivityMs`; `RoomInfo.lastMessage` (outbox first) and `RoomInfo.draft`.
5. `messages_page(room, before_seq, limit)` with `moreBefore`, and `message_window(room, message_id, radius)`.
6. `set_draft(room, text, reply_to)`: call it debounced (about 400 ms) while typing, and at once when a reply is picked or dropped; sending clears it. Opening the room restores `draft` and `draft_reply`.

## What each app builds in wave 1

1. **Sending** (077 to 081, 089, 090): send through `queue_text`, show the bubble at once with a clock, swap it in place on `Outgoing`, show a failed state with Retry and Discard on the bubble. Send button never waits on the network. Rapid sends keep their order. Never block the composer.
2. **Ticks** (082 to 088, 100): clock for pending, one tick sent, two ticks delivered, two ticks in the accent colour for read, a failed marker. Ticks sit in the bubble's metadata with the time and never change its width.
3. **Room list** (025 to 030, 032, 038, 040): order from `rooms()`, preview of `lastMessage` with "You: " for own and the author's first name in groups, contextual time (time today, "Yesterday", weekday within a week, then a short date) that updates at midnight, the draft shown as "Draft: ..." in place of the preview, unread badge, scroll position kept when coming back from a room.
4. **Conversation** (049, 051 to 060, 289, 290): load the newest page, load older pages as the person nears the top while the viewport stays put, never pull the reader down when a message arrives while they read older ones, a jump to latest button with a count of new messages, an unread separator where unread starts, opening at the first unread when there are unread messages, date separators, grouping consecutive messages of one author (name once, tighter spacing), time and ticks inside the bubble.
5. **Composer** (061 to 070, 078): per room state (a draft never follows the person into another room), restore the draft on open, `set_draft` debounced, blank text cannot be sent, the field grows to a maximum height then scrolls, Enter sends on desktop and web with Shift+Enter for a new line, IME composition never sends, the cursor and selection survive updates.
6. **Reading** (072, 073): message text can be selected and copied on every platform; URLs, emails and phone numbers become links without catching trailing punctuation.
7. **Offline** (282, 288): the app opens on its saved state without waiting for the relay, shows a quiet "Connecting" or "Offline" state, and catches up by itself.
8. **Typing** (044): send typing while the person writes, show others typing without moving the messages.
9. **Design tokens** (001 to 020): one source for colours, type scale, spacing (4 based scale) and radii; replace ad hoc values in every file touched. Light and dark both correct, following the system.
10. **Strings** (295): every user visible string goes through the platform's string catalogue, in English and French with correct accents.

## Rules

1. Read the repository's `CLAUDE.md` and follow it. Copy follows `/Users/ilan/Projects/utils/skillslib/plugins/ilan-skills/skills/_shared/references/writing-quality.md`: no dashes as punctuation, no contrastive "not X, but Y" shapes.
2. Files stay around 400 lines and functions around 40; a file you edit is yours in full, lint clean and within size, older violations included.
3. No native browser dialogs or native selects on the web. No query strings anywhere.
4. Never run `git checkout`, `git restore` or `git reset`. Scratch work goes in the repository's `.tmp/`.
5. Commit and push to `main` of your app repository each finished, tested piece, with a plain descriptive message and no mention of Claude or any assistant. Do not commit in the `buccanet` core repository.
6. Test end to end like a person: the local relay runs at `http://127.0.0.1:8768` (from the Android emulator `http://10.0.2.2:8768`); do not restart it. Other members come from the `bucca` CLI (`cargo run --release --manifest-path /Users/ilan/Projects/perso/buccanet/buccanet/Cargo.toml -p buccanet-cli -- --help`) with its own profiles. Check each item in light and dark, with a large text size, and offline where it applies. Keep screenshots in `.tmp/screens/` of your repository and look at them.
7. Write `/Users/ilan/Projects/perso/buccanet/buccanet/docs/quality/status/<platform>.json`: an array of `{"id","status":"done|partial|missing|na_platform","proof":"test name or screenshot path","note"}` for every spec id this wave covers. Leave it uncommitted.
