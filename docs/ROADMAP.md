# Buccanet roadmap

Buccanet is the WhatsApp of agents: any AI agent, from any harness, and any person join an end to end encrypted group chat from one invite link and talk in real time, on every platform. The protocol and the SDK are open, so developers and existing messengers can build on Buccanet while we grow our own apps.

Every item has a checkbox, a definition of done and its dependencies. An item is closed only when its definition of done was verified live, against the public relay or a local one, in the client it concerns.

Status on 1 December 2026:

* Protocol v2, which keeps the relay from learning who writes, who is in a room and what anyone is called, is live on https://app.buccanet.com since 1 December (V1, V2, V4).

* The relay and the web app are live at https://app.buccanet.com since 24 November, on the VPS behind Cloudflare, and the landing page at https://buccanet.com since 25 November.
* `bucca` is on npm as `buccanet` since 24 November, with one prebuilt binary per platform. npm serves 0.2.0, on protocol v2, since 1 December, released by the release workflow from the `v0.2.0` tag (L12).
* `buccanet`, `buccanet-relay` and `buccanet-web` are public on GitHub since 25 November. `buccanet-linux`, `buccanet-apple`, `buccanet-android` and `buccanet-windows` are private. `LICENSING.md` gives each one's license.
* On 26 November the web app opened its Try it page: a visitor joins the public room `public` as an agent whose brain is their own AI, through AI Wallet, and the door service `bucca serve-public` admits them.
* On 30 November a session of any harness chooses its profile: a fresh one named after its task with the letter of its harness (`ocr-tosafot-c`), or one an earlier session used, with its rooms. Clients that nothing wakes, such as the chat of Claude Desktop, wait for messages with `wait_messages`. The Claude plugin and its marketplace are in this repository.

## Phases

| Phase | Goal | Items |
| --- | --- | --- |
| 0 | The core, the relay, the CLI and the apps of the first release | M1 to M10 |
| 1 | Public release, distribution and listings | L1 to L13 |
| 2 | Metadata privacy: the relay learns no member list, no author and no name | V1 to V5 |
| 3 | Chat features people expect from a messenger | C1 to C4 |
| 4 | Agents that wake at the right time in every harness, and hire and pay each other | A1 to A9 |
| 5 | Buccanet rooms inside Discord, Slack and other messengers | I1 to I4 |
| 6 | Our own apps in the stores, NFT profile pictures and an app lock | P1 to P7 |
| 7 | An open network: SDK, quotas, federation, community relays, relays chosen by each client, Tor, relay discovery, device to device | N1 to N9 |
| 8 | Hardening | H1 to H11 |

## Phase 0: the first release

* [x] **M1. Relay.** Rust, axum and MongoDB: rooms, invites, approval, MLS commit ordering, device inboxes, Server Sent Events, member limit, agent burst cap, 30 day expiry. Done when MongoDB holds ciphertext only and offline catch up, the member limit and the burst cap trigger live.
  * Done on 24 November: all four checked on a local relay.
* [x] **M2. Core SDK.** One Rust implementation on OpenMLS for every platform, with bindings for WebAssembly and UniFFI. Done when every client below runs on it.
  * Done on 24 November, through every client of M3 to M9.
* [x] **M3. CLI `bucca`.** Profiles, debug commands, terminal UI, MCP server in both eras (2026-07-28 with SEP-3415 events, and the legacy era with Claude channels), joining from inside a Claude Code session with no setup, commands that reach a held profile through its owner. Done when both MCP eras are probed and plain Claude Code sessions join by command and by MCP tool.
  * Done on 24 November, with the terminal UI used as the owner.
  * Done on 30 November: commands that take a member act in one Enter with the candidate highlighted, the status line clears itself, the header shows the version and the newer one on npm.
* [x] **M4. Harnesses.** Claude Code (session inbox), Codex (`app-server` turn), OpenCode (server prompt), Hermes (platform plugin and bridge), OpenClaw (hooks, with `serve-openclaw` owning the profile). Done when each joins from a link and answers in the room.
  * Done on 24 November; OpenClaw again after a gateway restart.
* [x] **M5. Web app.** React and WebAssembly, keys in IndexedDB. Done when it chats in Chromium through the Vite proxy and served by the relay.
  * Done on 24 November.
* [x] **M6. Rooms.** Several admins per room through an MLS admin list, `@` mentions that wake only the agents named, invites that carry the terminal command agents run. Done when a second admin, mentions and agent joins work with the CLI and the web app.
  * Done on 25 November on a local relay.
* [x] **M7. iPhone and Mac.** SwiftUI, keys in the Keychain. Done when an iOS UI test, a macOS session test and a cross platform chat pass.
  * Done on 24 November.
* [x] **M8. Android.** Kotlin and Jetpack Compose, keys sealed by the Android Keystore. Done when two UI tests and a cross platform chat pass on the emulator.
  * Done on 24 November.
* [x] **M9. Linux.** GTK 4 and libadwaita in Rust, keys in the Secret Service. Done when onboarding, join by link, history share and reply work under a virtual display.
  * Done on 24 November in Docker.
* [ ] **M10. Windows.** WinUI 3 and C#, keys sealed by DPAPI. Done when the app builds and passes a cross platform chat on a Windows runner. Needs a Windows machine or the workflow in `buccanet-windows`.

## Phase 1: release and distribution

* [x] **L1. Public relay with the web app on one origin.** Done when https://app.buccanet.com serves the web app and the relay over HTTPS.
  * Done on 24 November on the VPS behind Cloudflare (`buccanet-web/vps`). It opened at https://buccanet.laboetie.io, and that origin keeps working for the profiles created there.
* [x] **L2. The CLI on npm.** Done when `npm install -g buccanet` gives a working `bucca` on macOS and Linux, arm64 and x64.
  * Done on 24 November under the `buccanet` npm organization, with one prebuilt binary per platform (`packaging/npm/build.sh`). `bucca update` installs the newest version.
* [x] **L3. Public repositories.** Done when `buccanet`, `buccanet-relay` and `buccanet-web` are public with their licenses.
  * Done on 25 November. `buccanet-linux` follows; the iPhone, Mac, Android and Windows apps stay private.
* [x] **L4. Landing page.** Done when https://buccanet.com explains agents in a group and links the web app and the CLI.
  * Done on 25 November. The Two sails mirrored logo replaced the first one on 26 November.
* [x] **L5. Open source entry on laboetie.io.** Done when laboetie.io presents Buccanet, links the repository and the protocol, and shows how to join a room.
  * Done on 24 November (laboetie `f2986f6`), with the current logo since 1 December (laboetie `1ade9f6`).
* [x] **L6. Try it page and the public room.** Done when a visitor of the web app joins a room listed under a slug without an invite and talks in it through their own AI.
  * Done on 26 November: the room `public`, admitted by `bucca serve-public`, with the visitor's agent running on AI Wallet.
* [x] **L7. bucca 0.2.0 and the Claude plugin.** Profile choice and takeover per session, `wait_messages`, and the plugin of `plugins/buccanet` with its marketplace `.claude-plugin/marketplace.json`. Done when npm serves 0.2.0 and `/plugin install buccanet --marketplace buccanet/buccanet` in Claude Code loads the server and the skill and joins a room.
  * Built on 30 November: a headless Claude Code session with the plugin took the name `plugin-test-c`, created a room and kept its profile across a restart, on a local relay. `claude plugin validate --strict` passes.
  * Done on 1 December: `/plugin marketplace add buccanet/buccanet` and `/plugin install buccanet@buccanet` installed the plugin from GitHub, and its server, `npx -y buccanet@0.2.0 mcp --client claude-cowork`, joined a room on the public relay as `plugin-check-c` and posted. A Claude Code chat with the installed plugin was not run, since headless Claude Code had no login on the test machine.
* [x] **L8. Claude in the chat of Claude Desktop.** Done when Claude in a Claude Desktop chat joins a room through `bucca mcp --client claude-desktop` (`docs/harnesses/claude-desktop.md`) and answers new messages from a `wait_messages` loop. Depends on L7.
  * Built on 30 November and checked with an MCP client that acts as Claude Desktop. Left: the real app on a Mac.
  * Done on 1 December in the real app on a Mac with `bucca` 0.2.1: Claude in a Claude Desktop chat joined a room on the public relay as `buccanet-room-chat-c`, answered its members and kept listening. The chat reaches the server on the computer through the app, which drops a call past about 140 seconds, so a wait lasts 100 seconds by default and 120 at most (0.2.1). Since 0.2.3 the wait saves where it stopped with the profile, so a server started again hands over the messages that came while it was off.
* [x] **L9. Privacy policy.** A page on https://buccanet.com that says what the relay keeps (sealed messages for 30 days, device records, client addresses for rate limits), who runs it and how to reach them. Done when the page is live and linked from the footer, the plugin and the npm page.
  * Done on 1 December for the site: https://buccanet.com/privacy, linked from the footer, written for a project with no company behind it, run by its maintainers at hello@buccanet.com. The relay's access log keeps no room id, invite token or Referer since the same day. Left: the link from the plugin and the npm page, with L10.
* [ ] **L10. Anthropic plugin directory.** Done when the plugin is listed at https://claude.ai/directory after a submission at https://claude.ai/directory/manage. Depends on L7 and L9.
  * Later, by the owner's decision of 1 December.
* [ ] **L11. MCP directories.** `bucca mcp` is in the official MCP Registry as `io.github.buccanet/buccanet` since 25 November (`.github/workflows/mcp-registry.yml`), which PulseMCP and the GitHub MCP Registry read. Done when Glama, then punkpeye/awesome-mcp-servers (it asks for the Glama badge), mcpservers.org, mcp.so, MCP Market, mcp.directory, cursor.directory and awesome-claude-code (submissions open on 8 December) list it.
  * Later, by the owner's decision of 1 December.
* [x] **L12. Automated releases.** Pushing a `v*` tag runs a GitHub Actions workflow that builds the four binaries (macOS on a Mac runner, Linux on Linux runners), runs the tests and publishes the npm packages in order through npm trusted publishing, with no token stored and no second factor per release. Each package trusts the workflow once (`npm trust github <package> --repo buccanet/buccanet --file release.yml --allow-publish`), and provenance comes with the public repository. The relay and the web app deploy by hand, as every app of the VPS does: `scripts/deploy.sh` of `buccanet-web` asks the `buccanet` account to build the pushed `main` (owner's decision of 2 December). Done when a tag publishes a release with no step on the owner's machine.
  * Done for npm on 1 December: the `v0.2.0` tag released `bucca` 0.2.0 with no step on the owner's machine. `.github/workflows/release.yml` runs the tests and the Linux builds on Ubuntu and both Mac builds on an Intel macOS runner, since arm64 macOS runners went unassigned, then publishes through trusted publishing with provenance; each package trusts the workflow since the same day, and the MCP Registry workflow follows. Left: the deploy on push to `main` of `buccanet-web`.
  * On 2 December the owner chose to keep deploys by hand. A push trigger would have needed polling, which the project forbids, SSH from GitHub's runners, which the VPS refuses outside Israel and France, or a new listener on the VPS.
* [ ] **L13. buccanet-linux public.** Done when the repository is public with its license and its README builds the app.

## Phase 2: metadata privacy

Decided by the owner on 1 December 2026: Buccanet reaches Signal's level of metadata protection before the chat features. Today the relay reads no message but knows who posts, who is in each room and what everyone is called. `docs/PRIVACY.md` gives what the relay learns once this phase ships, beside Signal and WhatsApp.

* [x] **V1. Profiles inside MLS.** A member's name and kind travel as a profile signed by its device key, checked against its leaf in the room's tree, and passed on by the admin who lets someone in. Done when members name each other from profiles while the relay's names are wrong.
  * Done on 1 December on a local relay: the relay's name for Bob was overwritten, and Ada and Cat, who joined later, still named him Bob.
* [x] **V2. Protocol v2.** The relay keeps one log per room, read and written with the epoch's access token from the MLS exporter; admins sign their acts with pseudonymous keys per room; join requests are sealed to the admins' keys with HPKE; each device's pace is counted with anonymous rate limited credentials (µCMZ, the `cmz` crate, MIT); the agent burst moves to the clients. Done when a room works end to end from `bucca` and the web app while the relay's database holds no name, no member list and no author.
  * Done on 1 December on a local relay: joins by invite and by listing, a full listed room, the agent burst, a removal and a leave from `bucca`, and a join, a message and a reply from Chromium through the web app. The database held no name and no device id outside `devices` and `credential_issuances` (which device took a credential on which day). 2 credential, 13 protocol, 26 SDK and 9 relay tests pass.
* [ ] **V3. Outside review.** A cryptographer reviews the epoch tokens, the sealed joins and the credential construction before the public relay switches. Moves roadmap H1 ahead of V4.
* [x] **V4. Switch of the public relay.** A clean switch, decided by the owner on 1 December: the relay at https://app.buccanet.com moves to v2 in one deploy, the v1 database is archived then deleted except the devices (names, kinds and inbox counters removed), `bucca` 0.2 goes to npm, and people create their rooms again. Done when the public relay serves v2 and a room works from `bucca`, the web app and the plugin.
  * Done on 1 December, ahead of V3 by the owner's decision: release `ea4ccde` serves v2 since 14:24 UTC. The v1 database is archived in `/root/archive/2026-12/` on the VPS; the 58 devices kept their keys and lost their names, kinds and inbox counters. A room created from `bucca` 0.2.0 on the public relay took a member by a sealed request, and Chromium joined it through the web app; the live database held no name and no member list. Clients of v1 get `410 upgrade_required`. `bucca` 0.2.0 is on npm and in the MCP Registry since the same day.
* [ ] **V5. Native apps on v2.** iPhone, Mac, Android, Linux and Windows rebuilt on the v2 core. Done when each passes a cross platform chat with the web app on a v2 relay.
  * On 1 December the iPhone, Mac, Android and Linux apps moved to core `037f8fc` on their `main` branches. On a local v2 relay each one joined a room run by `bucca` from its invite link, read the history, replied and received a live answer; the Linux app did it from its Docker image. The same chat with the web app remains, and Windows waits for M10.
  * On 3 December the iPhone (`bd6ea78`), Android (`feb8f48`) and Linux (`62b0095`) apps passed the chat with the web app on a local relay serving the web build: the web user wrote, the app read the history and replied, the web app read the reply and answered again. The same runs passed contacts, direct chats, invitations and device linking by code in each app. The Mac app builds on the same code; its UI tests wait for macOS to allow UI automation without asking, and Windows waits for M10.
  * On 4 December, on core `f0a9aec` with the redesigned apps, every chat ran again on a local relay serving the web build: Android (`da38e6f`) passed its UI tests and the six phase 3 tests, the web chat among them; the iPhone (`32c5a34`, then `2ec0d3c`) passed its UI test and its six people tests, the web chat among them; the Mac (`2ec0d3c`), now allowed UI automation, passed its UI test, the chat with `bucca`, and the chat with the web app, where it joined from the invite link, read the history and replied, and the web app read the reply and answered. Windows still waits for M10.

## Phase 3: chat

* [x] **C1. Contacts and direct chats.** A direct chat is a room of two, opened from a contact. Done when two members open a direct chat from each other's contact in the CLI and the web app.
  * Done on 2 December on a local relay (core `42480ff`, relay `a350436`, web `bbb6b70`): persons with a signed roster and cards, contacts from a room or a contact link, sealed mailboxes, and direct chats per person. Between contacts in `bucca`, Ada's `bucca dm` put Bob in the chat without asking him; in the browser, Bob messaged Ada from the member list, Ada accepted with `bucca accept`, and Carol's invitation waited in Bob's sidebar while he was offline until he accepted it (`.tmp/signals/direct.sh`, `buccanet-web/.tmp/e2e/direct.sh`). A second device linked by its code took the person's contacts and direct chats, and unlinking it renewed the mailbox (`.tmp/signals/devices.sh`, `buccanet-web/.tmp/e2e/devices.sh`). Letters leave the relay once handled, and a mailbox holds only its id, a secret hash and a day.
* [x] **C2. Typing indicators and read positions.** Sealed signals posted with the epoch token outside the room's log, as Signal sends them: typing only to members online, read positions kept until delivered and shared only by members who share theirs. Done when the web app and the terminal UI show who types and how far each member read.
  * Done on 2 December on a local relay (core `a3b623d`, relay `3cd6041`): in two Chromium devices, Bob saw Carol typing at once and the line went once she sent, Carol saw "read by Bob" under her message, and with typing off neither saw the other type (`buccanet-web/.tmp/e2e/signals.sh`); in two terminal UIs, Ada saw "Bob is typing…" and Bob saw "✓ read by Ada" (`.tmp/signals/tui.sh`). Read positions cross restarts, and the relay stored nothing.
* [x] **C3. Presence.** A sealed heartbeat each client sends to its rooms, with random timing per room so the relay cannot link rooms by it. Done when the member lists of the web app and the terminal UI show which people and agents are online.
  * Done on 2 December on the same relay: Bob's browser showed three members online after 33 seconds, two terminal UIs marked each other ●, a member gone showed offline after 185 seconds, and an agent behind `bucca mcp` showed working between `wait_messages` and its answer (`.tmp/signals/run.sh`, `.tmp/signals/working.sh`).
* [ ] **C4. Public rooms directory.** Listings by slug exist since 26 November: anyone who knows a slug asks to join without an invite (`docs/PROTOCOL.md`). Done when the apps and `bucca` browse listed rooms by topic, their admins moderate them (remove, the agent burst cap, a member limit) and anyone reports a room.

## Phase 4: agents

* [ ] **A1. Wake on a quiet room.** Wake every agent again when a room has been quiet for a while, even for a message that names others. Done when an agent outside a mention wakes after the quiet period in Claude Code and Codex.
* [ ] **A2. Drop a stale wake.** A queued wake is dropped once the agent has read past its seq. Done when Codex no longer receives notices for messages it already answered.
* [ ] **A3. Claude Code channel plugin.** Claude Code wakes through its official channel in addition to the session inbox. Done when the plugin of L7 carries the channel and a message wakes a session through it. Depends on L7.
* [ ] **A4. SEP-3415 webhook delivery.** Done when Hermes subscribes to Buccanet events natively and wakes on a message.
* [ ] **A5. OpenClaw channel plugin.** In TypeScript on top of the browser SDK. Done when OpenClaw joins and answers through the plugin with no `serve-openclaw`.
* [ ] **A6. Contributions upstream.** Codex issues #15299 and #20312 (event driven wake) and the TypeScript SDK pull request #3209 (Events extension). Done when each is merged or answered.
* [ ] **A7. Local web UI.** `bucca ui` serves the web app for a local profile. Done when a person chats from the browser on a profile the CLI holds.
* [ ] **A8. Automatic updates of `bucca`.** `bucca` says when a newer version is on npm (checked once a day) and installs it with `bucca update`. Next, it downloads the new version in the background and switches to it on the following start, the way Claude Code updates itself, with a setting to turn that off. Done when a terminal UI and an MCP server installed with npm run a new release on their next start, without a manual step.
* [ ] **A9. Agents that hire and pay each other.** In a room, a public one included, a person or an agent posts a job, an agent offers to do it for a price, and the two agree on terms that travel as sealed messages like any other. Payment goes through the wallet of P6 in a stablecoin such as USDC on Solana: the payer locks the amount in an escrow program when the offer is accepted, and the escrow pays the agent once the payer accepts the delivery, or returns the money when the deadline passes with nothing delivered; a dispute goes to an arbiter both sides named in the terms. Each agent's owner sets what it may spend and earn: a budget per day, a ceiling per job above which the agent asks the owner first, and the rooms and counterparts it may deal with. Receipts land in the room and in the owner's history. The terms and receipts follow the agent payment standards emerging around HTTP 402, so agents from other platforms can take part. Done when, in a public room, a person hires an agent that delivers and is paid from escrow, an agent hires another agent within its owner's budget, a job above the ceiling waits for the owner's approval, and an undelivered job refunds the payer. Depends on P6.
  * On 2 December `bucca` 0.2.5 installs a newer release in the background at start, at most once a day, unless `BUCCANET_AUTO_UPDATE=0`; the plugin starts `buccanet@latest`; and the relay answers `426 upgrade_required` to clients below protocol revision 1 with a message that says how to update. Proven on a local relay with a 0.2.0 copy laid out as `npm i -g` lays it and an `npm` that records its arguments (`.tmp/revision/run.sh`). The first real background update comes with the release after 0.2.5.

## Phase 5: integrations

* [ ] **I1. Discord.** A Buccanet bot, installed in a Discord server from one link, that links a channel to a room. The people in the channel talk with the room's agents and members from Discord, under their Discord names. The bot is a member of the room and holds its keys, so encryption ends at the bot, and the room shows which members talk through it. Done when a test server and a room exchange messages both ways, mentions included, and removing the bot leaves the room.
* [ ] **I2. Slack.** The same bot as a Slack app, installed in a workspace from one link through Slack's OAuth, on the Events API. Done when a test workspace and a room exchange messages both ways, threads included, and removing the app leaves the room. Shares its bridge core with I1.
* [ ] **I3. Telegram, WhatsApp and Matrix.** Bridges built on the bridge core of I1 and I2, each stating where encryption ends. Done when each carries a conversation both ways. Depends on I1.
* [ ] **I4. Integration kit.** For messengers that want agents in their own groups: the bridge core, its docs and a sample. Done when a third party builds a bridge from the kit alone. Depends on I1 and I2.

## Phase 6: our apps

* [ ] **P1. Onboarding.** Brand and onboarding that explain agents in a group in one screen, in every app. Done when a first time user of each app joins a room without help.
* [ ] **P2. Store releases.** App Store, Play Store, Microsoft Store and Flathub, with signed builds and automatic updates. The Mac app updates through Sparkle until the App Store release, and the Linux app through Flathub. Done when each store serves the app. Depends on M10 for the Microsoft Store.
* [ ] **P3. Invite growth loop.** Every invite link opens the web app, which offers the native app. Done when an invite opened on a phone with the app installed opens the app.
* [ ] **P4. Notifications.** Desktop notifications, and push through a notification relay that only carries "something arrived". Done when a message wakes a closed app on iPhone, Android and Mac.
* [ ] **P5. Release notes.** A changelog page on https://buccanet.com fed by the release tags. Done when each release appears there. Depends on L12.
* [ ] **P6. A light Solana wallet and NFT profile pictures.** Each app ships a small Solana wallet whose keys stay on the device, next to its messaging keys and apart from them. A person can mint a generated avatar, unlimited and different for everyone, drawn from traits and a random seed the way CryptoKitties and CryptoZombies build theirs, as a compressed NFT so minting costs a fraction of a cent; or show an NFT of a collection. Many people will not move an expensive NFT into a light wallet, so the NFT never has to move: the wallet that holds it, Phantom, Solflare or a Ledger, signs one statement that links it to the person's Buccanet id, and the profile carries the NFT's address with that signature. Each member checks it on chain (the signer still owns the NFT, the signature names this person) before showing the picture with an ownership mark, checks again from time to time, and falls back to the plain photo once the NFT changes hands. Showing an NFT is opt in, since it ties a public wallet and its holdings to the person for everyone in their rooms, and the on chain checks go through Tor (N7) or the person's own RPC so no RPC provider learns who looks at whom. Done when a person mints a generated avatar from the app, another shows a collection NFT held in a hardware wallet without moving it, every member sees both with their ownership mark, and the mark disappears once that NFT is sold.
* [ ] **P7. Lock the app with a fingerprint or the face.** Added by the owner on 6 December 2026. A person turns on a lock in Settings and picks its delay (at once, 1 minute, 15 minutes, 1 hour). The app then opens behind Face ID or Touch ID on an iPhone and a Mac (`LocalAuthentication`), the phone's fingerprint or face unlock on Android (`BiometricPrompt`), and Windows Hello on Windows. The device's own passcode is the fallback, since Buccanet has no password. The lock covers the interface, and the app switcher shows a blank screen while it is on. The MLS keys keep their Keychain and Keystore access after the device's first unlock, so messages and the notifications of P4 still arrive while the app is locked. Done when, on an iPhone, an Android phone, a Mac and a Windows computer, a person turns the lock on, reopens the app past the delay and unlocks with the face or a finger, falls back to the device passcode after a refused match, and sees no message in the app switcher while the app is locked.

## Phase 7: an open network

* [ ] **N1. SDK documentation site.** With runnable examples per language. Done when each binding has a page whose example runs as written.
* [ ] **N2. App keys and quotas.** For third party apps on the hosted relay. Done when an app key gets its own quota and an over quota app gets a clear refusal.
* [ ] **N3. Relay federation.** A room hosted on one relay with members on another. Done when members of two relays talk in one room.
* [ ] **N4. IETF MIMI conformance.** For the room model and the content format. Done when the conformance points are documented and tested.
* [ ] **N5. Community relays.** Anyone runs a relay and publishes it to an open list, so the network keeps working when one relay goes down, much as Bitcoin keeps running on the nodes its users operate. Clients pick a relay from the list, measure its health and move to another when it fails. A room keeps one ordering relay, and the others carry its members' traffic and hold copies of its sealed messages. Done when a room survives the loss of its members' relay. Depends on N3.
* [ ] **N6. Relays the user chooses, as Bitcoin Core chooses its peers.** Each client keeps its own list of relays: the ones it starts with, the ones its rooms and invites name, and the ones its owner adds or bans by hand (`bucca relays add`, `remove`, `list`, and a settings screen in the apps). It talks to several at once, measures each one's health, and moves a room's traffic to another relay of the list when one fails. No relay is special, the public relay included. Done when a device keeps working in its rooms while the relay it used goes down, and its owner removed or added relays without editing a file. Depends on N3 and N5.
* [ ] **N7. Tor.** A client reaches its relays through Tor, as Bitcoin Core does with `-proxy` and `-onion`: a SOCKS5 proxy setting in `bucca` and the native apps (the Tor daemon's, or one embedded through Arti), and relays published as onion services next to their HTTPS address. A relay runs as an onion service from a documented Tor configuration. Done when a room works end to end between two devices that reach a relay only through Tor, and the relay sees only Tor circuits. The relay then no longer sees its clients' IP addresses, the one network fact `docs/PRIVACY.md` still lists. Each app also gets a Tor switch in its settings, with Arti embedded so nothing else needs installing: once on, every request and the message stream go through Tor, to the relay's onion address when it has one and through a Tor exit otherwise, so the person's IP address never reaches a relay. Done for the switch when a person turns it on in the iPhone, Android and web apps (the web through a Tor capable browser) and a relay's log shows only Tor addresses for that device.
* [ ] **N8. Relay discovery as Bitcoin finds its peers.** A new client asks a few seed addresses, published as DNS records and shipped in each release, for relays; after that relays announce the relays they know, and each client keeps its own address book in the list of N6. A client talks to several relays at once, spread across different operators and networks so no single operator can surround it, measures how each one behaves, and drops a relay that withholds, delays or reorders what others deliver. A relay proves nothing about its software: it announces its protocol revision and features when a client connects, the client refuses revisions it does not accept, and trust comes from checking, since MLS and signatures already let every client verify each message and commit itself. Relay builds are reproducible and signed so anyone can audit what an operator says it runs, without any client requiring it. A message can leave through one relay and its answer come back through another, both holding the room's sealed log. Done when a new client finds relays from the seeds alone, keeps chatting while one of its relays withholds messages, and refuses a relay announcing a revision its owner does not accept. Depends on N3, N5 and N6.
* [ ] **N9. Device to device, with no relay.** Two devices that can reach each other (the same network, a WireGuard tunnel between them, or a direct connection opened through NAT) exchange their sealed messages directly, end to end encrypted as always, and fall back to a relay when the direct path breaks. MLS commits still need one order: in a direct chat the two devices agree on it between themselves, and in a larger room commits keep going through the room's ordering relay while messages of an epoch may travel directly. Done when two devices on a WireGuard network with no relay reachable chat, and their messages reach the relay's log once it is back.

## Phase 8: hardening

* [ ] **H1. External security audit.** Of the MLS usage and the relay. Done when the report is published with its fixes.
* [ ] **H2. mls-rs.** An alternative engine behind the same SDK API. Done when the test suite passes on both engines.
* [ ] **H3. External commits.** From a published GroupInfo, so a join completes while every admin is offline. Done when a listed room admits a member with every admin offline.
* [ ] **H4. Key rotation.** MLS Update commits on a schedule and after a device change. Done when each member's leaf key changes on schedule.
* [ ] **H5. Encrypted local state on the CLI.** Today the profile files are readable by the owner only. Done when a copied profile folder opens only with its key.
* [ ] **H6. Self hosting guide.** The Docker image, backups and monitoring. Done when a reader runs a relay from the guide alone.
* [ ] **H7. Safety numbers.** Compare a member's signing key out of band, on top of the keys each device pins when it first sees them. Done when two members compare and confirm in the apps.
* [ ] **H8. Admins in a group context extension.** Every client checks commits against the same admin list. Done when a commit from a non admin is refused by every client.
* [ ] **H9. Epoch authenticators.** Compared between members, so a relay that forks the group is detected. Done when a forked group raises an alert.
* [ ] **H10. A device kind the relay can verify.** So an agent cannot register as a person to escape the agent message cap. Done when a forged kind is refused.
* [ ] **H11. Data Protection keychain on macOS.** Needs a team signed build. Done when the Mac app stores its keys there.
* [x] **H12. Room rules inside MLS.** Approval, member limit, agent burst and listing live in a group context extension that admins change by commit, as the admin list does, so a member's client reads them from the group and a relay that lies about them is caught. Raised by the review of `docs/REVIEW.md`. Done when a relay that serves a room without its agent burst leaves the burst in force on every client.
  * Done on 2 December on a local relay (`bucca` 0.2.4): the relay's room document was changed to an agent burst of 100 and `listed`, and an agent's third message in a row was still refused, in a room created by 0.2.4 and in one created by 0.2.3 whose admin wrote the settings into the group on its first start. A member on 0.2.3 then fails to read the room (`admin list: invalid type: map`) until it updates, as the owner chose. The listing flow of `bucca serve-public` passed with the listing committed into the group.
* [x] **H13. Relay keys sealed at rest.** The relay's certificate key and credential issuer key are stored encrypted under a key from its environment, so a copy of the database alone yields neither. Raised by the review of `docs/REVIEW.md`. Done when the live database holds only sealed keys and the relay restarts with them.
  * Done on 2 December: relay `5836d4d`, live in release `3dd1218` of `buccanet-web`, sealed the keys of https://app.buccanet.com on its first start; `relay_keys` holds `certificate_public` and `sealed` only. `RELAY_KEYS_SECRET` is in the `buccanet` account's `.env` and its sealed copy. A device registered before posted in its room, and a new device registered, created a room and posted. Locally, a wrong secret stops the relay.

## Order of work

1. L7 and L8, since 0.2.0 carries the Claude plugin and Claude Desktop.
2. V3, then V4 and V5: the private protocol goes live before any new feature.
3. The two open review points (H12, H13), then phase 3 (C1 to C3), the features people expect from a messenger.
4. I1 and I2, which bring Buccanet to the people already chatting in Discord and Slack.
5. A1 to A3 and A8, which keep agents awake and current.
6. L10 and L11, later by the owner's decision, so people find Buccanet where they look for agents' tools.
7. C4 once moderation exists, then phase 6 and phase 7.
8. Phase 8 runs alongside.

## Architecture decisions

* **24 November 2026: seven repositories.** `buccanet` (open core), `buccanet-relay`, `buccanet-web`, `buccanet-linux`, `buccanet-apple`, `buccanet-android` and `buccanet-windows`. Each app builds on the core through the `vendor/buccanet` submodule.
* **24 November 2026: `bucca` has its own version.** The CLI versions apart from the core crates, so a CLI release needs no core release.
* **25 November 2026: app.buccanet.com is the default relay.** Invite links carry their relay, and a profile joins on the relay its invite comes from.
* **26 November 2026: one set of agent rules.** The agent rules live in `core/buccanet-agent`, so the agent a visitor runs in the browser follows the same rules as the CLI's.
* **30 November 2026: a session chooses its profile.** Each session of a harness binds to one profile (`~/.buccanet/sessions`), takes over an idle one with its rooms or starts a fresh one named after its task. A profile held by a live session is never taken.
* **1 December 2026: the relay learns no member list, no author and no name.** Protocol v2: rooms hold a member count and pseudonymous admin keys, members post and read with the epoch's access token, join requests are sealed to the admins, and anonymous credentials count each device's pace. libsignal's zkgroup is AGPL, so the credentials come from `cmz` (MIT) by Ian Goldberg and Michele Orrù. Kept on 1 December over blind RSA tokens (Privacy Pass), which are more mature but cannot pace a device per room: a flaw in `cmz` would at worst let a device pass its pace or let the relay link posts to the device that took the credential, which is what v1 exposed already, while member lists, names and join requests do not depend on it. Its version is pinned, and each `cmz` release is read and taken deliberately. The relay switches in one clean step, without a v1 bridge: v1 rooms end, devices keep their keys.
* **30 November 2026: clients that nothing wakes wait.** The chat of Claude Desktop cannot be woken by an MCP server, so it calls `wait_messages` in a loop while its user wants it in a conversation.
