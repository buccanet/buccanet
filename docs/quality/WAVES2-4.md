# Waves 2 to 4 brief for the apps

The core for these waves is on `main` of `buccanet` at commit `08cfd53`, which also carries wave 5 below. Each app moves its `vendor/buccanet` submodule there and regenerates its bindings. `docs/SDK.md` "Messages in an app" lists every call; `docs/PROTOCOL.md` has "Changes to a message", "Attachments" and the `prefs` of "Several devices per person". Wave 1 (`WAVE1.md`) must be finished first; its rules apply unchanged.

## Wave 2: acting on messages (specs 071 to 076, 086, 091 to 140)

1. **Context actions.** Long press on touch, right click and a hover button on desktop and web, open the actions `message_actions(room, id)` allows, in this order: react bar, Reply, Copy, Forward, Star, Pin, Edit, Info, Delete. The pressed bubble stays in place and the rest dims slightly. Escape, Back or a tap outside closes it.
2. **Reactions.** A bar of six quick emoji plus "more" (a full picker with search) placed above or below the bubble so it never leaves the screen. A tap on your current emoji takes it back (`react(room, id, "")`), another replaces it. Pills under the bubble show emoji and count, highlight yours, animate in and out (scale 0.85 to 1, about 180 ms), and a tap opens the details sheet from `reactions(room, id)` with a filter per emoji. Double tap on touch reacts with the first quick emoji.
3. **Replies.** Swipe right on a bubble (touch) or the Reply action shows a quote card above the composer, removable; `queue_reply(room, text, id)` sends. A quote inside a bubble shows author and excerpt; a tap jumps to the message with `message_window` and highlights it briefly; a quote whose `deleted` is true says the message was deleted; one not `available` does not jump.
4. **Editing.** Edit puts the text in the composer in an editing mode with a clear banner and Cancel; `edit_message` updates the bubble in place, which shows "Edited" beside its time. `ChangeRefused` with `text` puts that text back in the composer and says why.
5. **Deleting.** "Delete for me" hides the message with an Undo snackbar for 5 seconds (`delete_for_me`, `undo_delete_for_me`). "Delete for everyone" asks in an in app dialog and turns the bubble into "This message was deleted". Offer only what `message_actions` allows.
6. **Selection.** A Select action enters multi selection: a count in the header, Copy (oldest first, as plain text), Forward, Star and Delete, each acting only on the messages that allow it.
7. **Forwarding.** A sheet lists rooms with search and multiple choice, then sends with `forward_message`; forwarded messages show a small "Forwarded" label.
8. **Stars and pins.** Star toggles `set_starred`; a Starred view lists `starred_messages()` and jumps to each. Pin asks for 24 hours, 7 days or 30 days and calls `pin_message`; the header shows a pinned bar from `RoomInfo.pinned` that cycles through pins and jumps to each.
9. **Info.** For your own message, a sheet lists each member with delivered and read from `receipts(room, id)`, and updates on `Delivery` events.
10. **Text.** Messages render `*bold*`, `_italic_`, `~strike~` and `` `code` `` the same way on every platform, mentions as highlighted names that open the member, links and emails as links. Typing `@` in a group opens a member picker anchored to the composer.

## Wave 3: organising and finding (specs 030 to 040, 261 to 274)

1. **Room actions.** Swipe actions on iOS and Android, a context menu on desktop and web: Pin or Unpin (`set_room_pinned`), Archive or Unarchive (`set_archived`), Mute with the four notification levels (`set_room_notifications`), Mark as unread or read (`set_marked_unread`), Lock (`set_room_locked`), Add to list (`set_room_lists`). Pinned rooms show a pin icon and stay on top; muted ones a muted icon.
2. **Archive.** An "Archived" entry at the top of the list with its count opens the archived rooms; a setting keeps archived rooms archived when a message arrives (`set_keep_archived`).
3. **Filters and lists.** Chips under the search field: All, Unread (unread messages or marked unread), Groups, and each list the person made; creating, renaming and deleting lists from the same place (`create_list`, `rename_list`, `delete_list`, `ListsUpdated`). Switching a filter never reloads from the network.
4. **Search.** One field above the room list searches as the person types (`search`), with sections for rooms, contacts and messages, the matching words highlighted from `ranges` (UTF-16 offsets); a message result opens the room at that message. In a room, a search mode steps through `search_room` results with previous and next and a "3 of 12" count, and a date jump uses `message_near`.
5. **Notifications.** One notification per room, updated as messages arrive, with the sender and text (the core decides with `notifies`); a reply action sends through `queue_text`; reading the room on any device (a `RoomUpdated` with unread 0) clears it; a locked room's notifications say only "New message".
6. **Lock.** A locked room opens only after the platform's own authentication (Face ID or Touch ID, BiometricPrompt, Windows Hello, polkit or an app passcode on Linux, a passcode on the web) and its previews show "Locked" in the list and in search.

## Wave 4: media (specs 141 to 180, 013, 014)

1. **Store.** Call `set_media_dir` (native) with a folder inside the app's data, or `setMediaStore` (web) with an IndexedDB backed store, at startup before `run`.
2. **Picking.** An attachment button opens Gallery, Camera, Document and, on desktop and web, drag and drop and paste. Multiple choice with numbered selection.
3. **Preparing.** A preview screen per item with caption, crop and rotate, drawing with colours and undo, and an HD toggle. Images are compressed (longest side 1600 px, about 80% JPEG; 3000 px in HD), videos transcoded with the platform encoder to H.264 within 16 MB, a thumbnail of 8 KB at most, width and height, durations. All of this runs off the main thread.
4. **Bubbles.** Images and videos reserve their aspect ratio before any byte arrives and show the thumbnail, then the full image; albums of several images show a grid with "+N"; videos show their duration and a play button; files show an icon, name and size; a progress ring follows `Transfer` events in both directions; a failed transfer offers Retry.
5. **Viewer.** Full screen, opening from the bubble with a continuous zoom, pinch and double tap zoom, swipe between the room's media, swipe down to close, share and save.
6. **Voice messages.** Hold the microphone to record with a live waveform and a timer; slide left to cancel, slide up to lock; pause and resume while locked; a preview before sending; the bubble shows a waveform that fills as it plays, the duration, 1x, 1.5x and 2x speed, and a draggable position; consecutive voice messages play in a row; playback continues outside the room in a small player; on phones the proximity sensor switches to the earpiece. Permission is asked when the person first holds the button.
7. **Wallpapers.** A per room wallpaper and bubble colour kept on the device, with a preview and enough contrast on every wallpaper.

## Wave 5: rooms (specs 054, 194 to 215, 218, 219, 275, 277, 278, 280, 298)

1. **What happened.** Messages with `system` render as centred, quiet lines in the timeline (joined, left, admin added or removed, title, description, photo, admins only, disappearing time, history sharing), localised, never as bubbles.
2. **Room info.** A room details screen: photo (admins change it with crop to a square, under 64 KB), title, description, members with admin badges and a verified mark, shared media, links and files, starred messages of the room, notification level (including "Mentions only"), lock, and for admins the settings: who can write (everyone or admins only), disappearing messages (off, 24 hours, 7 days, 90 days), history for new members. Actions for members are offered by role only.
3. **Admins only.** When `mayWrite` is false the composer is replaced by "Only admins can send messages" while reactions, votes and answers still work.
4. **Disappearing.** A timer icon in the header and on messages with `expiresAtMs`; `MessagesRemoved` removes rows without moving the reader.
5. **Polls.** A poll composer (question, 2 to 12 options added and removed in place, single or multiple choice); the bubble shows options with bars and counts that animate to the new values, your choice marked, voters per option in a details sheet, and a closed state; the author can close it.
6. **Events.** An event composer with title, start and end with the app's own date and time pickers, location and description; the bubble shows the date in the person's time zone with Going, Maybe and Declined counts and your answer; the author can edit or cancel; a local reminder before the start.
7. **Mentions of everyone.** Typing `@all` or `@everyone` is offered to admins in the mention picker and highlighted in the bubble.
8. **Safety numbers.** A member's sheet shows the 60 digit number in 12 groups and, on phones, a QR code to scan the other side; Mark as verified with `set_verified`.
9. **Unsupported.** A message with `unsupported` shows its text with a subtle "Update Buccanet to see this message" note.
10. **Block and report.** From a member's sheet, Block and Report remain distinct, each with an in app confirmation saying what happens.

## Rules and testing

The rules of `WAVE1.md` apply. Test every item end to end against the local relay at `http://127.0.0.1:8768` (`http://10.0.2.2:8768` from the Android emulator) with a second member: `bucca`, a second instance of your app, or another platform's app. Check light and dark, a large text size, offline for actions and sends, and look at the screenshots. Write the results for every spec id of these waves into `/Users/ilan/Projects/perso/buccanet/buccanet/docs/quality/status/<platform>.json`, next to the wave 1 results, uncommitted. Commit and push each finished, tested piece to `main` of your app repository.
