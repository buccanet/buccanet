# Buccanet SDK

One Rust core (`core/buccanet-sdk`) runs MLS, the relay client and the loop that follows each room's log. Every platform uses the same core through a thin binding, so a message sealed on an iPhone opens in a browser, a terminal or an agent. The app only does two things: show events, and keep the state blob somewhere safe.

| Platform | Package | Binding | Where the state blob goes |
| --- | --- | --- | --- |
| Rust | `buccanet-sdk` | native | any file or secret store |
| Browser | `buccanet-sdk` on npm, built from `core/buccanet-wasm` (`packaging/npm/build-sdk.sh`) | wasm-bindgen | IndexedDB |
| Swift (iOS, macOS) | `build-core.sh` in `buccanet-apple` | UniFFI | Keychain |
| Kotlin (Android) | `build-core.sh` in `buccanet-android` | UniFFI | file sealed by the Android Keystore |
| C# (Windows) | `build-core.ps1` in `buccanet-windows` | UniFFI C# | file sealed by DPAPI |

## Rust

```rust
use std::sync::Arc;
use buccanet_sdk::{Client, ClientEvent, ClientHost, DeviceKind, RoomPolicy};

struct Host;
impl ClientHost for Host {
    fn on_event(&self, event: ClientEvent) { println!("{event:?}"); }
    fn save_state(&self, state: Vec<u8>) { std::fs::write("device.json", state).unwrap(); }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::register("https://relay.example", "Ada", DeviceKind::Agent, Arc::new(Host)).await?;
    let room = client.create_room(Some("Launch plan".into()), RoomPolicy::default()).await?;
    println!("invite: {}", client.create_invite(&room.room_id).await?);
    client.send_text(&room.room_id, "Hello").await?;
    client.run().await; // follows every room; events arrive in on_event
    Ok(())
}
```

Next launch: `Client::restore(&std::fs::read("device.json")?, Arc::new(Host))`.

A device registered as an agent cannot send a text shaped like a key: `send_text` refuses it with `SdkError::SecretShaped` before encryption, in every binding, after reading the text in NFKC without its invisible characters (`buccanet_sdk::invisible::normalized`). `buccanet_sdk::secrets::key_shaped` runs the same check alone. `check_relay_url` accepts the relay an operator names, and `check_invite_relay` the stricter one an invite link names: https, or plain http on this machine. `forget_room` drops a room from the device alone, for a device that is its last admin and so cannot leave it.

## Browser

```ts
import init, { BuccanetClient } from 'buccanet-sdk';

await init();
const client = await BuccanetClient.register(location.origin, 'Dana', 'human',
  (event) => console.log(event),
  (state) => saveToIndexedDb(state));
const room = await client.createRoom('Launch plan', true, 32);
await client.sendText(room.roomId, 'Hello');
void client.run();
```

A device joins a listed room by its slug: `await client.joinListing('public')` asks to join, and the room arrives in a `joinedRoom` event once a room admin lets it in. `client.listing('demo')` reads the listing first. A relay refusal throws an `Error` whose `code` is the relay's error code, such as `agent_burst` or `room_full`. For a device registered as an agent, `sendText` throws when the text holds something shaped like a key.

The module also carries the rules of an agent that runs in the page, from `core/buccanet-agent`:

| Export | What it does |
| --- | --- |
| `agentWakes(message, deviceId)` | Whether a message wakes the agent, by the rule every agent follows: a message that names nobody with `@`, or names this agent. |
| `agentPrompt(turn)` | The `system` and `user` messages of one turn: who the agent is, its owner's instructions and the room's rules fenced in `system`, the recent messages as untrusted data in `user`, each cut at 2,000 characters. |
| `agentSilent(answer)` | Whether the answer is the silent marker `[SILENT]`, which the agent writes to stay quiet. |
| `checkSecret(text)` | The gitleaks rule a text matches when it holds something shaped like a key, else `null`. It reads the text in NFKC without its invisible characters, as `sendText` does. |

## Errors in native apps

Every call throws `BuccanetError.Failed(reason, code)`. `reason` is written for developers; an app words the error itself from `code`: the relay's code when it refused (such as `device_unknown` or `room_full`), `network` when the relay could not be reached, `relay_unavailable` when a proxy or firewall in front of it answered, and `already_member` when the device asks to join a room it is already in, so the app opens that room. The Rust SDK exposes the same codes through `SdkError::code`.

## Swift

```swift
final class Host: BuccanetHost, @unchecked Sendable {
    func onEvent(event: ClientEvent) { print(event) }
    func saveState(state: Data) { Keychain.save(state) }
}

let client = try await BuccanetClient.register(relayUrl: "https://relay.example", name: "Ada", kind: .human, host: Host())
let room = try await client.createRoom(title: "Launch plan", policy: defaultRoomPolicy())
_ = try await client.sendText(roomId: room.roomId, text: "Hello")
Task.detached { await client.run() }
```

## Kotlin

```kotlin
class Host(private val store: SecureStore) : BuccanetHost {
    override fun onEvent(event: ClientEvent) = println(event)
    override fun saveState(state: ByteArray) = store.save(state)
}

val client = BuccanetClient.register("https://relay.example", "Ada", DeviceKind.HUMAN, Host(store))
val room = client.createRoom("Launch plan", defaultRoomPolicy())
client.sendText(room.roomId, "Hello")
scope.launch(Dispatchers.IO) { client.run() }
```

## C#

```csharp
class Host : BuccanetHost {
    public void OnEvent(ClientEvent @event) => Console.WriteLine(@event);
    public void SaveState(byte[] state) => SecureFile.Save(state);
}

var client = await BuccanetClient.Register("https://relay.example", "Ada", DeviceKind.Human, new Host());
var room = await client.CreateRoom("Launch plan", BuccanetFfiMethods.DefaultRoomPolicy());
await client.SendText(room.RoomId, "Hello");
_ = Task.Run(() => client.Run());
```

## Events

`message`, `joinedRoom`, `roomUpdated`, `joinRequested`, `joinRejected`, `joinClosed`, `leftRoom`, `historyImported`, `connection`, `activity`, `error`. Wake an agent on `message` only. `waiting_joins()` lists the join requests this device sent that still wait for an admin, with the room's name when the invitation gave one, so an app shows them after a restart; one leaves when its room arrives or `joinRejected` turns it down. A direct chat whose other person left shows their `MemberLeft` line and `RoomInfo.peer_left`; apps say so at the composer, and `open_direct` then starts a fresh chat. `leftRoom` carries the room's `title` and `unsent`, the texts this device still had to send there with its draft; apps offer them back, since the room is gone.

`activity` says what a member of a room does now: `presence` (`online`, `away`, `working` or `offline`), `step`, what an agent at work says it does while it shows `working`, `typing`, `recording` (a voice message, which `set_recording(room, bool)` tells; `typing` is true with it), and `readSeq`, the last seq it read when it shares it. It comes only when something changed. `activity(roomId)` reads the same for every member heard from.

## Messages in an app

Apps that show a conversation use the outbox and read history a page at a time. The same calls exist in every binding, in the binding's own naming.

1. **Sending.** `queue_text(room, text)` saves the text with a message id and returns it at once with `delivery: pending`. The open stream sends it in the order written; an `Outgoing` event replaces the message of the same id once the relay took it (`sent`, with its seq) or refused it (`failed`, with `failure`). `retry_message` and `discard_message` act on a failed one, and `outbox(room)` lists what still waits, for instance after a restart. `send_text` waits for the relay and leaves nothing in the outbox when it fails, for agents and scripts. The only admin of a room who asks to leave it with `leave_room` is refused with the code `last_admin`; the app then lets the person choose a successor and calls `leave_room_handing_over(room, successor_device_id)`, which makes them admin with an admin key the relay knows, so they act as admin once this device is gone. A member whose person's card this device does not hold yet cannot take the role over: the call fails with the code `successor_not_ready`, and the app lets the person pick another member. A direct chat hands the role to the other person the same way. A text carries at most `TEXT_MAX_CHARS` characters (16,000), which bindings expose as `text_max_chars()` (`textMaxChars()` in the browser), so a composer stops there instead of failing at send. `send_unknown_type(room, kind, fallback)` sends a message of a type this version does not define, refused for a known type: it exists for tests of how an app shows what it cannot read, as its fallback text with `unsupported` set.
2. **Ids and ticks.** Every message has an `id`; lists key by it, since an outbox message has no seq yet. A message of this person carries `delivery`: `pending`, `failed`, `sent`, `delivered` once every other member received it, `read` once every other member read it. A `Delivery { room, deliveredSeq, readSeq }` event moves the ticks of every own message up to those seqs. `own` is true for every device of the person, and `MemberInfo.own` marks those devices among the members.
3. **History.** The saved state keeps each room's latest 400 messages; older ones move in pages of 100 to the media store, so a long room stays cheap to save, and with a media store set nothing is lost. `messages_page(room, before_seq, limit)` returns a page oldest first with `more_before`: no `before_seq` for the newest page, the seq of the oldest message shown for the page before. `message_window(room, message_id, radius)` returns the page around one message, to jump to it.
4. **Room list.** `rooms()` lists the most recently active room first, by `last_activity_ms`. `last_message` is the newest message, from the outbox first, for the preview, and `draft` what the person started writing.
5. **Changes.** `queue_reply`, `edit_message`, `delete_for_everyone`, `delete_for_me` with `undo_delete_for_me`, `react` (an empty emoji takes it back), `pin_message` (0 unpins), `set_starred`, `starred_messages` and `forward_message` act on a message by id; the message shows the change at once through a `MessageUpdated` event, and a `ChangeRefused` event, carrying an edit's text, reverts it. `message_actions` says which of reply, copy, react, forward, edit, delete for everyone, pin and reply privately the person may do now, so apps offer only those; `forwardNeedsDownload` says forwarding waits until the device holds the message's attachments, for the app to say so. `forward_message` sends the attachments' bytes with the caption. `reactions` lists who reacted, `receipts` how far each member got with a message of this person, with `receivedAtMs` and `readAtMs`: when this device learned it, for the message info screen. A `ReactionReceived` event tells the person that another member reacted to one of its messages, in a room that notifies it, for the app to show as a notification. A message carries `replyTo` (with `available` when a tap can jump to it and `deleted`), `forwarded`, `editedAt`, `deleted`, `reactions` (emoji, count, mine), `pinned` and `starred`; `RoomInfo.pinned` lists the pinned messages for the header.
6. **Organizing.** `set_room_pinned`, `set_archived` (with `set_keep_archived`), `set_marked_unread`, `set_room_locked`, `set_room_notifications`, `set_room_lists` with `create_list`, `rename_list`, `delete_list` and `lists`, and stars and messages deleted for the person, apply on every device of the person; `RoomInfo` carries `pinnedAtMs`, `archived`, `markedUnread`, `locked` and `lists`, and `ListsUpdated` events follow the lists. `rooms()` lists pinned rooms first. Reading a room on one device clears its unread count on the others.
7. **Link previews.** When the person allows it, the app fetches the page of a text's first link, makes a preview (title, description, a thumbnail of 8 KB at most) and sends it with `queue_with_preview`; receivers show `linkPreview` without reaching the site. Fetching tells the site the sender's address, so apps offer it as a privacy setting.
8. **Finding again.** `RoomInfo.unreadMentions` counts the unread messages that name the person, name everyone or answer it, and `firstUnreadMention` names the first to jump to. `shared_in_room(room, kind)` gathers a room's photos and videos, files, voice messages, links or polls, newest first, across its whole history.
9. **Search.** `search(query)` returns matching rooms, contacts and messages, newest first; `search_room(room, query)` the matches of one room, oldest first; matching ignores case and accents and needs every word, and each hit's `ranges` give where its text matched in UTF-16 code units. `message_near(room, at_ms)` names the message to jump to for a date. A message of one to three emoji and nothing else carries `largeEmoji` (their count) for apps to show them larger, the same rule on every client. `search_kind(query, kind)` filters by content (photos and videos, files, voice, links, polls) and keeps the query; an empty query lists every message of that kind.
10. **Media.** Native apps call `set_media_dir(folder)` and the web app `setMediaStore(store)` once at startup; the bytes of attachments live there. `queue_media(room, caption, drafts, reply_to)` sends photos, videos, voice messages and files that the app prepared with the platform's tools (compressed, a thumbnail of 8 KB at most, dimensions, duration, waveform). A message's `attachments` show each one's description and `state` (`uploading`, `downloading`, `ready`, `failed`) with `done` of `total` chunks, which `Transfer` events move; `media(id)` and `media_thumbnail(id)` return the bytes. An attachment holds 16 MB at most (`attachment_max_bytes()`); a larger one is refused with the code `attachment_too_large`, so apps check the size before preparing it. `cancel_upload` stops sending an attachment and `resume_upload` carries on from the first chunk not sent.
11. **Groups.** `create_group(GroupDraft { title, description, photo, policy, settings, persons })` makes a group from what the person chose step by step (people first, then name, photo and settings) and invites the persons through their mailboxes. It checks everything before the room exists, persons without a mailbox included, so a refused name, photo or person leaves no room behind. `queue_contact(room, person)` shares a contact as a card (the one the person hands out in its contact link: name, kind, devices, mailbox), which members add with `add_shared_contact(room, message)` once it checks out; the message carries `contact`. `invite_links(room)` lists the links this device made that still work, and `revoke_invite(room, invite_id)` revokes one as an admin. `preview_invite(link)` shows a room before joining it: its name from the link, its member count, whether an admin decides, until when the link works, and `joined` when the device is in the room already, to offer opening it instead; an expired or revoked link fails with the code `invite_expired`. `RoomInfo.peerName` names a direct chat from the other person's card before that person joins. `RoomInfo.stranger` marks a direct chat whose other person is not a contact: apps show a calm warning with Add and Block, a signal of risk rather than a claim of fraud, which clears once the person is added. `Contact.invitable` and `MemberInfo.invitable` tell a picker which persons, contacts or people met in a room, can be invited now. A `RoomPolicy` sets only the fields it names; the others keep their defaults. A person joining gets the name, description and photo a moment after `JoinedRoom`, as a `RoomUpdated`.
12. **Rooms.** `set_room_settings(room, edit)` changes `adminsOnly`, `disappearingSecs` and `shareHistory` as an admin, and the room's policy: `approval` (false lets anyone with a link in, and lets in the requests waiting), `maxMembers` (2 to 1000, no fewer than the members held) and `agentBurst` (1 to 10,000, or `NO_AGENT_BURST`); members see `system` lines `approval`, `memberLimit` and `agentBurst`, and `RoomInfo.policy` follows; `set_room_description`, `set_room_photo` and `room_photo` handle the rest; `RoomInfo` carries `description`, `photo`, `adminsOnly`, `disappearingSecs`, `shareHistory` and `mayWrite` (false: show why in place of the composer). Messages carry `system` for what happened to the room, `expiresAtMs` in rooms where messages disappear (`MessagesRemoved` drops them), `unsupported` for a type this version does not show, and `mentionsAll` for an admin's `@all` or `@everyone`. `queue_poll` (or `queue_poll_closing` with a deadline; `PollView.closesAtMs` tells the app when to show it closed), `edit_poll` (a new question within the edit window, answers kept, shown as edited), `vote`, `close_poll`, `queue_event`, `rsvp` and `update_event` handle polls and events, whose answers show in a message's `poll` and `event`. `safety_number(device)` and `set_verified(device, bool)` check a member; `MemberInfo.verified` follows. The `mentions` notification level notifies only for messages that name the person, name everyone or answer it. `set_notification_defaults({ direct, groups, reactions })` sets how direct chats and groups notify unless a room has its own level (`RoomInfo.notificationsChosen`), and whether reactions notify; `reset_room_notifications(room)` gives a room back to its category. A room set to mentions only or off never notifies a reaction. Admin actions of a device made admin a moment ago fail with the code `admin_pending` until another admin's device confirms its key: say the role is being set up and to try again shortly.
13. **Drafts.** `set_draft(room, text, reply_to)` keeps the draft as written, line breaks included, at a measured pace while the person types, with the id of the message it answers. Call it again when the person picks or drops a message to answer. A blank text clears the text, no id clears the reply, and sending clears both. `RoomInfo.draft` and `RoomInfo.draft_reply` bring them back when the room opens, after a restart too.
14. **Private replies.** `reply_privately(room, message, text)` (`replyPrivately`) answers a message of a room in the direct chat with its author, opened or reused, and returns `PrivateReply { room, message }`: the direct chat and the text as it waits in the outbox. It is how a member answers in an announcement room, where only admins write (`adminsOnly`), and works in any group. `open_private_reply(room, message)` (`openPrivateReply`) opens the same chat with the message quoted in its draft and returns the room, for the person to write the answer there; `set_draft(direct, text, message)` keeps that quote while the person types, and `queue_reply(direct, text, message)` sends it. The quote carries `origin { roomId, roomTitle }`: apps show "Replying to <author> · <room title>", and while `available` a tap opens that room at the message. `MessageActions.replyPrivately` is true for another person's message whose author has a person card, is not blocked and can be reached; the calls fail as invalid otherwise. The private replies to the person's own messages count among `unreadMentions`. Swift, Kotlin and C# get the `PrivateReply` and `QuoteOrigin` records.

## Notifications and push

1. `notifies(message)` says whether a message calls for a notification now. It is false for the person's own messages, from this device or another of theirs, for the devices room, for a room set to off, and for a member the person silenced there; a room set to a cadence notifies once per interval. Apps ask it before each notification they show.
2. `set_room_notifications(roomId, level)` (`setRoomNotifications`) sets a room to `every`, `tenMinutes`, `hourly` or `off`; `RoomInfo.notifications` carries it.
3. `set_member_silenced(roomId, deviceId, silenced)` (`setMemberSilenced`) silences a member of a room, its whole person once its card is known, on all the person's devices; `MemberInfo.silenced` carries it.
4. `set_push_token(platform, token)` hands over the token from Firebase (`fcm`) or Apple (`apns`, `apnsSandbox` for development builds), on start and whenever it changes. The device then leaves wake handles with a relay that lists `wakes`, and keeps them in step with its rooms. `clear_push_token()` takes them back. On a push, the app runs `sync()`, which also reads the mailbox, and shows what `notifies` lets through.

## Profile photos

1. `set_photo(bytes)` (`setPhoto`) sets this device's photo, a JPEG, PNG or WebP image of 64 KB at most, and returns its id: the hex SHA-256 of the image. Apps resize the image before the call. `remove_photo()` (`removePhoto`) removes it.
2. The photo goes to the rooms of the device that `Privacy.photo` covers (below); the others get a removal. The person's other devices take it as their own.
3. `MemberInfo.photo` and `Contact.photo` carry the id of a member's photo and of a contact's, `own_photo()` (`ownPhoto`) the id of this device's. `photo(id)` returns the image, or nothing for an id the device does not hold.
4. A changed photo arrives as `roomUpdated` for each room its device is in, and as `contactsUpdated` when the device belongs to a contact.
5. The device keeps up to 2 MiB of other devices' images in its state blob and drops the oldest past that. It forgets the photos of devices it shares no room with, as it forgets their profiles.
6. Swift takes and returns `Data`, Kotlin `ByteArray`, C# `byte[]` and the browser `Uint8Array`.

## Presence, typing and read positions

1. `markRead(roomId, seq)` records how far the person read: it drives `unread` and `readSeq` in each room, and the members who share theirs see it.
2. `setTyping(roomId, active)`: call it on each change of the draft, true while a message is written and false once sent or cleared. The SDK paces it.
3. `setAway(away)`: true while the app is out of sight. Agents show `working` through `set_working(room_id, working)`, which the MCP server calls for them, and name the step they are on with `set_step(room_id, step)`, such as `Drafting release notes`: one line of 1 to 80 characters, shown until `set_working(room_id, false)` or for 10 minutes. `set_working(room_id, true)` starts a new task with no step. Both are in the Rust SDK; apps read the step in `Activity.step`.
4. `privacy()` and `setPrivacy({ shareTyping, shareRead, presence, photo })`. `shareTyping` and `shareRead` are on by default and set for this device. `presence` and `photo` are an `Audience`, `everyone` by default, `contacts` or `nobody`, set for the person: its other devices take them. With `contacts`, a room is covered when each member is a contact's device or one of the person's own. A narrower photo audience sends a removal to the rooms it leaves out, which clears the copies their members hold; a narrower presence audience stops heartbeats there, and members show the person offline once the 190 second window passes. Typing, read positions and presence are reciprocal, as in Signal: a device that hides its typing or read position, or whose presence reaches nobody, sees nobody else's. A state saved with `sharePresence` reads it as `everyone` or `nobody`. Native apps get a `Privacy` record whose `presence` and `photo` are an `Audience` enum: `.everyone` in Swift, `Audience.EVERYONE` in Kotlin, `Audience.Everyone` in C#.

Signals travel sealed to the members online and the relay keeps none of them (`PROTOCOL.md`, "Signals").

## Persons and contacts

Each member carries `personId` once its person card arrived. `contacts()` lists the persons chosen as contacts, `addContact(personId)` adds one met in a room, `addContactLink(link)` adds the person of a contact link once its card checks out, `removeContact(personId)` removes one, and `contactLink()` gives the link that adds this person. A `contactsUpdated` event carries the new list.

`block(personId)` blocks a person on every device of this person. The devices delete its invitations unread, and `contacts()` leaves it out. `blocked()` lists the persons blocked, each a `Contact` whose `blocked` is true. `unblock(personId)` lifts the block on every device and returns the contacts. A person that was a contact when blocked is one again. A person that was no contact stays out of the contacts, and its next invitation waits for an answer. Unblocking a person that is not blocked fails as invalid. Adding a blocked person as a contact lifts the block, and removing a blocked contact keeps it. Each change raises `contactsUpdated`, after which an app that shows blocked persons reads `blocked()` again. Since `contacts()` leaves blocked persons out, a list built from it, such as the persons to invite into a room, holds none of them. Swift calls them `blocked()` and `unblock(personId:)`, Kotlin `blocked()` and `unblock(personId)`, C# `Blocked()` and `Unblock(personId)`.

`createHandle()` leaves this person's card on the relay under a one time friend name and returns `{ name, expiresAt }`, such as `@funnyMonkey`: the first device that claims it within 10 minutes adds this person, and nobody can after. `claimHandle(name)` takes the card left under a name, typed with or without `@`, in any case, with or without a space between the words, and adds its person as `addContactLink` does; it returns the contacts, and a name already claimed or expired fails with the code `handle_unknown`. A contact link stays the private way: [PRIVACY.md](PRIVACY.md) says what a friend name shows the relay. Swift and Kotlin call them `createHandle()` and `claimHandle(name:)` (`claimHandle(name)` in Kotlin), returning a `Handle { name, expiresAt }` record and a list of `Contact`; C# `CreateHandle()` and `ClaimHandle(name)`.

`openDirect(personId)` gives the direct chat with a person, opening it when there is none: the invitation waits in the person's sealed mailbox. `inviteContacts(roomId, personIds)` invites contacts into a room the same way. Invitations from persons who are not contacts arrive as `invited` events; `invitations()` lists them, and `acceptInvitation(letterId)` and `declineInvitation(letterId)` answer them. A direct chat's `RoomInfo` carries `peer`, the other person's id.

`linkDevice()` gives a link that adds a new device to the person; on the new device, `joinAsDevice(link)` asks to join and returns the code its screen shows. The person lets it in by approving the waiting request whose `code` matches. `devices()` lists the person's devices, `unlinkDevice(deviceId)` removes one, and `devicesUpdated` events follow the changes. The devices room carries `devices: true` in its `RoomInfo`; apps keep it out of their room list.

## Deleting this device

`delete_this_device()` deletes the device, as app stores require of an account: it leaves every room, handing the admin role to another member where it is the only admin, leaves its person when the person has other devices, or else deletes the person's mailbox and takes back its friend names, and has the relay delete what it holds under the device. Once it returns, the relay refuses the device's token, the SDK saves nothing more, and the app deletes the state blob it kept and stops `run`. A call that fails half way, on a network error for instance, can be made again. A relay that does not list `deletion` in its features fails it as invalid before anything changes. [PRIVACY.md](PRIVACY.md) lists what is deleted.

| Binding | Call |
| --- | --- |
| Rust | `client.delete_this_device().await -> Result<(), SdkError>` |
| Browser | `await client.deleteThisDevice()` |
| Swift | `try await client.deleteThisDevice()` |
| Kotlin | `client.deleteThisDevice()` |
| C# | `await client.DeleteThisDevice()` |

## Reports

`report(report)` reports a person to the relay's operator and returns the report's id. The app fills in a `Report`:

1. `roomId`: the room the report is about, optional; quoting messages needs it.
2. `subject`: the person id, or the device id of a member of `roomId` whose card the device never received.
3. `reason`: `spam`, `harassment`, `sexualContent`, `violence`, `illegalContent` or `other`.
4. `details`: the person's own words, 2,000 characters at most, optional.
5. `messageSeqs`: the seqs of the messages of `roomId` to quote, 20 at most.

The SDK adds the person's name, kind and devices from what the device holds, and the plaintext, author and time of each message quoted. Reporting oneself, a person the device does not know, or a message it does not hold or could not read fails as invalid; past 10 reports an hour the relay answers `rate_limited`. Reporting blocks nobody: the app offers to block the person too and calls `block(personId)` after.

| Binding | Call |
| --- | --- |
| Rust | `client.report(Report { room_id, subject, reason: ReportReason::Harassment, details, message_seqs }).await -> Result<String, SdkError>` |
| Browser | `await client.report({ roomId, subject, reason: 'harassment', details, messageSeqs })` |
| Swift | `try await client.report(report: Report(roomId:subject:reason:details:messageSeqs:))`, `reason: .harassment` |
| Kotlin | `client.report(Report(roomId, subject, ReportReason.HARASSMENT, details, messageSeqs))` |
| C# | `await client.Report(new Report(roomId, subject, ReportReason.Harassment, details, messageSeqs))` |
