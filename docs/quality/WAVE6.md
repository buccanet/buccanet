# Wave 6: the specs no wave named

Thirty one specs of `SPECS.md` stayed in scope without belonging to a wave. This wave covers them on every app. The rules of `WAVE1.md` still apply: build the platform's way, test each item end to end against the local relay with `bucca` as the other members, look at screenshots in light and dark, at a large text size and in French, commit each tested piece, and record each id in `status/<platform>.json`.

The core for this wave is `d15a693` or later. It adds what the items below name: `set_recording` and `Activity.recording` (045), `ChatMessage.largeEmoji` (184), `queue_contact`, `add_shared_contact` and `ChatMessage.contact` (191), and `RoomInfo.stranger` (279).

Many of these items may already hold. Audit each one first against its spec text: when it holds, mark it done with the proof; when it does not, build it.

## Navigation and structure

1. **021 Main navigation.** The main destinations (chats, archived, contacts, settings, as the app has them) sit in a persistent navigation, each with an icon and a distinct active state.
2. **022 Platform conventions.** iOS follows iOS conventions (tab bar, large titles, swipe back), Android follows Android (Material navigation, system back, predictive back), desktop follows keyboard and mouse conventions (shortcuts, hover, context menus, focus rings), and the web adapts to its width.
3. **023 Kept state.** Leaving a destination and coming back keeps its scroll, filter and search; an update that arrives meanwhile changes the data without resetting what the person was looking at.
4. **024 Main action.** New chat is the one primary action, easy to reach with the thumb on phones, and opens the people picker at once, before the contacts finish loading.

## Conversation header and bubbles

5. **041 Header.** Back, avatar, name and a status line; it keeps its height when a status (typing, online, recording) comes and goes, and stays put while scrolling.
6. **042 Profile access.** The whole name and avatar area is one target that opens the conversation's details.
7. **043 Presence.** "online" under the name only from presence the member shares, expiring as `Activity` says, never inferred from connectivity.
8. **045 Recording.** Call `set_recording(room, true)` when the person starts recording a voice message and `false` when it stops or is sent; show "is recording a voice message…" apart from typing when `Activity.recording` is true.
9. **046 Alignment.** Outgoing on one side, incoming on the other, for texts, media, files, voice and forwarded messages, mirrored in right to left languages.
10. **047 Bubble width.** Width follows the content with a minimum, and a maximum between 75 % and 85 % of the conversation's width; short messages never become wide rectangles.
11. **048 Tail.** The tail marks the first message of a group from one author, not each message, in the bubble's color and corner.
12. **050 Author colors.** In groups, the author's name takes a color derived from its device or person id, stable as members come and go and readable in both themes.

## Emoji

13. **181 Emoji panel.** The emoji picker takes the keyboard's place at a similar height; the composer keeps focus and text, and switching does not make the conversation jump.
14. **182 Recent emoji.** Recently and often used emoji come first, by a rule of recency and frequency, keeping the skin tone the person chose.
15. **183 Graphemes.** Composed sequences, flags, families and skin tones count and delete as one grapheme; the composer never splits one with a backspace.
16. **184 Large emoji.** Show a message larger when `largeEmoji` is 1 to 3; the core computes it, so every client agrees.

## Sharing and safety

17. **191 Share a contact.** From the attachment menu, pick a contact and send it with `queue_contact`; a message with `contact` shows a card with the name, an Add button (`add_shared_contact`) when the person is not a contact yet, and Message.
18. **279 Strangers.** When `RoomInfo.stranger` is true, show a calm banner at the top of the direct chat: "Not in your contacts", with Add and Block (and Report from Block). It is a signal of risk, never a claim of fraud, and it goes once the person is added.
19. **220 Bursts.** Many messages, joins and reactions arriving at once update the list in batches: no full re-render per event, rows keyed by message id.

## Architecture and quality

20. **283 to 287.** The core keeps the persistent outbox, stable ids and atomic saves (see `docs/quality/ARCHITECTURE.md`). In the app: render lists keyed by message, room and attachment ids, never by index; keep no mutable copy of a shared counter (read unread counts and badges from `RoomInfo`).
21. **291 Media cache.** Decoded images and thumbnails stay in a memory cache with a size limit; the bytes stay in the media store; nothing asks the network for what the device holds.
22. **292 Scheduling.** Input, scrolling and touch feedback come first; decoding, thumbnails, indexing and saving run off the main thread and stop when no longer needed (leaving a search cancels it).
23. **293 Budgets.** Measure on the app: local feedback under 50 ms, an optimistic message under 100 ms, opening a held conversation under 250 ms. Record the numbers in the status note.
24. **294 Accessibility.** Every control has an accessible name, role and state; a screen reader reads a message with its author, time and reactions and reaches its actions; large text, increased contrast and reduced motion are followed.
25. **296 Wide screens.** Wide windows show the list and the conversation side by side; resizing keeps drafts and audio playing.
26. **299 Robustness.** Run the app's flows with the network cut and back, the app killed mid send, and a rotation or resize mid action; record what held.
27. **300 Coherence.** Walk every screen once more for consistent wording, spacing, icons and states, and fix what stands out.
