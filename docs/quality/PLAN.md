# Quality plan

245 specifications of `SPECS.md` are in scope (`decisions.json`). The audits in `audit/` rate each one against the core and relay, the web app, the iPhone and Mac apps, the Android app, the Linux app (GTK 4) and the Windows app (WinUI 3). Every wave brings all six apps to the same level.

## Where we stand

| | done | partial | missing |
| --- | --- | --- | --- |
| Web | 16 | 70 | 157 |
| iPhone | 46 | 62 | 137 |
| Mac | 46 | 61 | 135 |
| Android | 43 | 56 | 146 |

The core needs nothing for 115 specs, already covers 15, covers 40 in part and lacks 75.

Defects found on every platform, fixed in wave 1:
1. A message written on another device of the same person arrives as someone else's (`envelopes.rs:55`).
2. Sending waits for the relay, and the client message id changes on each retry (`messaging.rs:45`, `messaging.rs:70`).
3. Rooms sort by their own message counter, so a busy old room outranks the one that just spoke.
4. Each new message scrolls the reader to the bottom, and the whole history loads at once.
5. Drafts live in memory only, and on web and Mac a draft follows you into the next room.
6. Web and Apple cannot open without the relay.

## How each wave is built

1. **Core first.** Protocol changes go to `PROTOCOL.md`, then the protocol crate, the SDK, FFI and wasm, with tests on a real relay. A new envelope type is ignored by older clients, so each wave ships without breaking anyone.
2. **Then the six apps in parallel**, each against the same SDK calls.
3. **Tracking.** `status.json` holds, for every spec and platform, its state and the proof: a test name and a screenshot path. The triage page gets a matrix view of it. Screenshots stay out of git.
4. **Testing.**
   1. Core: `cargo test` and the relay suites.
   2. Web: Playwright on a local relay and web app.
   3. Android: Compose UI tests and screenshots on the emulator.
   4. iPhone: XCUITest and screenshots on the simulator.
   5. Mac: XCUITest and screenshots.
   6. Linux: GTK tests and screenshots in the Docker image of `e2e.sh`. Windows: the session tests, plus screenshots on a Windows machine or CI runner.
   7. Each spec is checked in light and dark, with large text, and offline where it applies. Cross platform flows, such as a reaction sent from Android appearing on the Mac, run with `bucca` and two apps at once.
5. **Release.** A wave ends with a core bump, a relay and web deploy, and store builds, each confirmed with you first.

## Waves

1. **Foundations.** The six defects above, plus:
   1. a local message store with paging (282, 287, 059, 289, 290);
   2. a persistent outbox with stable message ids, and pending, failed and retry states (077 to 081, 089, 090, 283);
   3. delivery receipts (082 to 088, 100);
   4. persisted drafts (038, 070, 078);
   5. reading position, unread marker, jump button and new message counter (055 to 058, 060);
   6. design tokens for spacing and radius on every app, a light theme and icons on web, and string catalogues in English and French (001 to 020, 294, 295).
2. **Message actions.**
   1. Edit, delete for me and for everyone, and reactions, with ordering and idempotency (091 to 099, 101 to 120).
   2. Replies, forwards, pins, stars, multi select and message info (121 to 140, 086).
   3. Copying text, formatting, links and mentions (071 to 076).
3. **Organisation.**
   1. Pin, archive, mute, mark unread, filters and lists, synced across a person's devices (030 to 040).
   2. Search across rooms and within one (261 to 268).
   3. Notifications grouped by room, reply from a notification, and read state synced across devices (269 to 272).
   4. Chat lock (273, 274).
4. **Media.**
   1. Photos, albums, files, video and a viewer (161 to 180). Media is stored on people's devices only. It travels as sealed chunks in the room log, like text, and leaves the relay with the log after 30 days. Each device downloads it on arrival and keeps the only lasting copy.
   2. The photo editor (167, 168).
   3. Voice messages (141 to 159).
   4. Wallpapers (013, 014).
5. **Rooms.**
   1. Room settings and moderation: admins only posting, announcements, invite preview and @all (201 to 215, 218, 219).
   2. Disappearing messages (275), privacy controls (277, 278) and safety numbers (280).
   3. Polls and events (194 to 200).
6. **Finish.** Accessibility, performance budgets measured on devices, fault injection tests and a full matrix check (291 to 300).
