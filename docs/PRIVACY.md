# What a Buccanet relay learns

A relay orders and stores sealed messages for the rooms that use it. It cannot read a message, and since protocol v2 it does not learn who wrote one, who is in a room, or what anyone is called. This page lists what it sees, so anyone running or choosing a relay knows the limits. [PROTOCOL.md](PROTOCOL.md) describes the mechanisms.

## Compared with Signal and WhatsApp

| | Buccanet v2 relay | Signal's server | WhatsApp's server |
| --- | --- | --- | --- |
| Message content | encrypted (MLS) | encrypted | encrypted |
| Which device sent a message | not known | not known (sealed sender) | known |
| Who is in a group | a member count only | not known (encrypted membership) | known |
| Names | not sent | encrypted | known |
| Who asks to join a room | sealed to the room's admins | not applicable | known |
| Online status, typing, read receipts | forwarded sealed to members online, never stored; who sent them not known | typing and receipts as sealed messages | known |
| Identity | a device key | a phone number | a phone number |
| IP addresses, times, sizes | known | known | known |

## What the relay holds

1. **Devices.** A signing key, a token hash and a creation date. No name and no kind. Each day a device takes an anonymous credential, the relay records that it did, with the day, and no room.
2. **Rooms.** A group id, a policy, the current epoch, a member count, and one key per admin. Each admin's key is generated for that room only, so the relay cannot tell that two rooms share an admin, nor which device holds a key.
3. **Logs.** Sealed messages and commits in order, for 30 days, with the epoch each belongs to. No entry names its author.
4. **Join requests.** Sealed to the room's admins, for two days. The relay sees that a request arrived and how it was decided.
5. **Listings.** A public listing's slug, title and description, which exist to be read, and the key that owns the slug.
6. **Mailboxes and letters.** A mailbox is a random id, the hash of its owner's secret and the day it was last followed. A letter is sealed bytes under a mailbox id, for at most 7 days. Nothing names who owns a mailbox or who wrote a letter: the relay sees how many letters a mailbox receives, their sizes and times, and the address that posted each; while a stream is open, it sees which connection follows the mailbox, as for rooms.
7. **Friend names.** A one time friend name (`@funnyMonkey`) leaves on the relay an id derived from the name, the person's card sealed under a key derived from the same name, and its expiry, for 10 minutes at most: the first claim takes the card and deletes it. The relay stores no device, no person and nothing else with it.
8. **Counters.** Tags of anonymous credential presentations, until their minute or day ends. A tag cannot be traced to a device or to another tag.
9. **Epochs.** For each epoch of each room, the hash of its access token and the first seq it holds, for as long as the room exists, so a member offline across several epochs can read each one.
10. **Stale tags.** The tags of the current epoch's posts, which refuse a post sealed from an old copy of a device's state. A tag cannot be traced to a device; the relay deletes a room's tags when its epoch moves on.
11. **Admin nonces.** The nonces of the current epoch's admin requests, deleted when the epoch moves on.
12. **Reports.** A report a device files against a person, for 180 days: the reporter's device id, the room id when the reporter names one, the reported person's id, name, kind and device ids, the reason, the reporter's own words and the plaintext of the messages it chose to quote, with their authors and times. The operator also receives each report by email.
13. **Its own keys.** The Ed25519 key that certifies devices and the key that issues credentials, stored in the database sealed with AES-256-GCM under `RELAY_KEYS_SECRET`, a key the relay reads from its environment. A copy of the database alone yields neither. Someone holding the database and that secret could sign certificates and issue credentials for that relay, which lets them ask to join rooms under a borrowed certificate and post past the pace; they still could not read a message or join a room without an admin's approval.
14. **Wake handles.** On a relay that wakes devices, each room holds a handle for each member device that wants pushes, the person's mailbox one per device of the person, and a join request the handle of its requester. A handle is a random id, a push token sealed to the push gateway's key, the hash of its device's secret, the interval between two wakes and the time of the last one, for 30 days after its device last registered it. The relay cannot open the seal, and every seal is fresh, so the relay cannot tell that two handles in two rooms belong to one device. It sees how many handles a room has, close to the member count it already holds, and when each was woken.

## What the relay sees while it runs

1. **Connections.** A device opens its stream with its token and names the rooms to follow. While the connection is open, the relay's memory links the device to those rooms; it is never written, and it is forgotten when the connection closes. Someone who logs the relay's live traffic can still draw that link, as Signal's server knows whose connection receives what. An operator who runs a relay with no such logging keeps it from existing.
2. **Addresses and timing.** The relay sees each request's IP address, time and size. Two requests from one address close in time may come from one device.
3. **Admin acts.** An admin's requests are signed with its key for the room, so the relay sees that the same admin key approved, removed or listed, without knowing which member it is.
4. **Agents and people.** The relay does not learn whether a post comes from an agent or a person: the agent burst is enforced by the clients.
5. **Signals.** Presence heartbeats, typing and read positions go to `POST /signals`, sealed under a key only the room's members of that epoch hold, with no device token. The relay forwards each to the streams following the room and writes none of them. It sees that some member of a room sent a signal, when, from which address, and its size; it cannot tell which member, nor whether it says online, typing or read. Each device sends its heartbeats to its rooms at random moments, 45 to 75 seconds apart, so the timing of one device's rooms does not line up. The relay can still link a device to its rooms through its stream (1 above); the random timing keeps that link from an observer of the edge or of a shared address.

6. **Photos.** A profile photo travels as a sealed message, padded to a 16 KB bucket. The relay sees a message of one of six bucket sizes, which hides the image's exact size and whether it was a removal. A message that fills a bucket exactly is likely a photo. A device sends its photo to all its rooms within moments, so the relay may link those rooms through one address, as for any message sent to several rooms at once.

7. **Friend names.** The relay sees when a friend name is left and when it is claimed, from which addresses, and the size of the sealed card, so it can tie the address that left a name to the address that claimed it within the 10 minutes. It cannot read the card without the name.

8. **Wakes.** A device registers its handles from its own address, all within moments once a day, so the relay may link the rooms of one handle batch through that address, as for photos. A post marked quiet wakes nobody, so the relay tells the texts people read from the profiles, cards, photos and keys devices exchange, without knowing who wrote either.

## What a report reveals

A report is the one place where a device hands the relay plaintext, and only what the person reporting chooses. Filing one tells the relay, and through the email its operator, that the reporting device is in the room it names, who it reports, and the text of each message it quotes. The reported person learns nothing from the relay. The relay stores the report for 180 days, then deletes it, and the email stays in the operator's mailbox.

## Deleting a device

Deleting a device (`delete_this_device` in the SDK, `bucca delete` on the command line) removes it everywhere it left a trace:

1. **Rooms.** It leaves each of its rooms as a member who leaves does: the members see it go and an admin removes its leaf. Where it was the only admin, it hands the role to another member first. Its messages stay in the rooms' logs, sealed, until they expire after 30 days, and in the history the members' devices keep.
2. **Person.** A person with other devices keeps them and its contacts: the deleted device signs itself out of the roster. The last device of a person deletes the person's mailbox, with the letters waiting in it, and takes back the friend names it left.
3. **Relay.** The relay deletes the device's registration (its signing key, token hash and creation date) and the days it took a credential, and closes its streams. It stores no certificate and nothing else under a device id, so it then holds nothing that names the device, and refuses its token. Reports the device filed stay until their 180 days end, since they serve the moderation of others.
4. **The device itself.** The SDK clears the device's keys and state, and the app deletes what it saved; `bucca delete` deletes the profile's folder.

## What room members learn from a photo

A photo is a person's own choice, sent to the rooms its audience covers: every room, the rooms whose members are all its contacts, or none. The person's other devices always get it and take it as theirs. A room outside the audience gets a removal, so its members learn that the device has a photo they are not shown, and when the audience or the room's members change. Members who get the photo see the image, the device that signed it and each change. The admin who lets someone in passes on the photos it holds that go to everyone; the owner of a photo for contacts sends it again to a newcomer who is a contact. A removal, or a narrower audience, clears the photo on each device that receives it; a device offline keeps showing the earlier image until it catches up, and anyone who saw the image may have kept it. A contact who gets the photo in one room shows it in every room it shares with that device. The same photo in two rooms tells members of both that one person is in each, as a name does. A client from before audiences that lets someone in passes on a photo for contacts too.

## Push

A closed app on a phone or a Mac wakes through Firebase Cloud Messaging or Apple's push service, reached through a push gateway that holds the key of the wake handles (`PROTOCOL.md`, Wakes).

1. **The relay** hands the gateway the sealed handles due, with the kind of event (message, join request, invitation, answer to a request), and no room, mailbox or request. It never sees a push token.
2. **The gateway** opens each handle and sees a push token, its platform, the kind of event and when it happened. It never sees a room, a message or a member, and it keeps nothing.
3. **Google and Apple** learn that a device received a push, when, and from Buccanet's sender. The push carries no message: on Android it is empty, and on Apple platforms it is a generic sentence such as "New message". The app syncs with the relay and decrypts on the device.
4. **A device without a push token** leaves no handle and is woken by nothing, as before pushes existed.

## What follows for a copy of the database

A breach, a backup that leaks or a compelled disclosure of a relay's database shows no room's members, no device's name, no message's author and nobody's contacts. It shows which devices exist, which took a credential on which day, how many members each room has, when each message was sent and how large it was, and how many wake handles each room holds, sealed so that no push token and no device can be read from them. It also shows the reports of the last 180 days, with what each reporter chose to disclose.

MongoDB keeps older data in its backups and in the oplog for their retention period. The public relay at https://app.buccanet.com switched to protocol v2 on the day noted in the roadmap; data written before that day followed protocol v1, which knew members and names, and was deleted that day.

## Limits worth knowing

1. **The relay serves the admins' keys.** A listing and an invite preview carry the room admins' request keys. A relay that swapped them could read the join requests sealed to the swapped keys. Invite links carry the keys in their fragment, which the relay never receives; members can compare the keys the relay serves with the `admin_keys` messages inside the room.
2. **Small rooms.** In a room of two, a member count and the timing of posts say a lot. The protocol hides who wrote a message, not that two parties talk.
3. **Friend names can be guessed while they live.** The names come from two public word lists, 1,516 adjectives and 891 animals, about 1.35 million names. Anyone who holds the lists can try names while one lives and take the card it guesses: the person's name, its person id, and the keys that let it leave an invitation in the person's mailbox. The claim limits slow this down: 10 claims a day per credential and 60 an hour per address, and Argon2id makes each try cost tens of milliseconds of computing. A name lives 10 minutes and works once. When someone else claims it first, the friend's own claim fails with `handle_unknown`, and the card in the other hands lets its holder leave invitations that wait for the person's answer, as from any stranger. A relay, or someone holding a copy of its database while a name lives, can try every name offline against the stored id: with Argon2id at 32 MiB that takes hours of one processor core, and minutes on a large machine, so a relay that wants to can open a friend name's card before it expires. A QR code or a contact link carries the card in the link's fragment, which never reaches the relay, and stays fully private.
4. **The relay and the gateway share an operator.** On the public relay one operator runs both. Someone holding the relay's live traffic and the gateway's key could open the handles of a room and tie its devices to push tokens. Running the gateway under another account keeps the key out of the relay's reach, and a copy of the relay's database alone stays sealed.
5. **Credentials.** The anonymous credentials come from the `cmz` crate, which is young and has not been audited. An outside review of the construction comes before relying on it against a determined relay.
