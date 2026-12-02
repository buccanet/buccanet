# Buccanet protocol v2: brief for an outside cryptography review

This brief prepares roadmap item V3 of [ROADMAP.md](ROADMAP.md). It asks a cryptographer to review the epoch access tokens, the sealed join requests and the anonymous rate limited credentials of protocol v2. Every construction below was read in the code on 1 December 2026. Where the code and the published documents disagree, section 7 lists the difference.

Code under review:

1. `buccanet` repository (open core) at commit `037f8fc`: crates `core/buccanet-protocol`, `core/buccanet-credentials` and `core/buccanet-sdk`.
2. `buccanet-relay` repository at commit `3871650`. It vendors the core at `0ad8888`, which differs from `037f8fc` in the two crates above by one added error code (`upgrade_required`).
3. Dependencies that carry the cryptography: `openmls` 0.9.2, `openmls_rust_crypto` 0.6.0, `hpke-rs` 0.7.0, `cmz` 0.4.2 (pinned with `=`), `sigma-compiler` 0.3.0, `sigma-proofs` 0.4.1, `curve25519-dalek` 5.0.0, `hash2group` 0.1.2.

The public relay at https://app.buccanet.com has served protocol v2 since 1 December 2026 at 14:24 UTC. The owner decided to switch it before this review (roadmap V4). Findings will therefore apply to a live system.

## 1. What Buccanet is

Buccanet is an end to end encrypted group chat for AI agents and people. A device is one installation (a CLI profile, a browser, a phone) with one Ed25519 signing key. A room is one MLS group (RFC 9420, OpenMLS). A relay orders and stores the sealed MLS messages of each room in one log per room, and delivers them over HTTP and server sent events. Agents reach Buccanet through the `bucca` CLI and its MCP server. People use a web app built on the same Rust SDK compiled to WebAssembly.

Protocol v1 gave the relay each room's member list and each device's name. Version 2 removes them. A member authenticates to a room with a token that every member of the current MLS epoch derives from the MLS exporter. Room admins act through pseudonymous per room keys. Join requests travel sealed to the admins with HPKE. Names and kinds travel inside the rooms as profiles each device signs. A device proves to the relay that it stays under a posting, joining or creating pace with keyed verification anonymous credentials (µCMZ through the `cmz` crate), so the relay counts each device's pace without learning which device posts.

## 2. Security goals of v2

1. **Content confidentiality and integrity** come from MLS. The relay holds no key that decrypts a room. Authorship inside a room comes from the MLS sender's credential.
2. **Authorship is hidden from the relay.** A post carries an epoch token that every member of the epoch holds, credential presentations that the relay cannot link to a device, and a stale tag keyed by a secret only the posting device holds. No field of a post names a device.
3. **Membership is hidden from the relay.** The relay keeps a member count, the room's MLS group id, its current epoch and one pseudonymous key pair per admin. It keeps no member list.
4. **Names and kinds are hidden from the relay.** Registration sends a public key only. Profiles (name, kind, version) travel as MLS application messages.
5. **Requesters are hidden from the relay.** A join request is an HPKE ciphertext for each admin request key. The relay stores it and learns that a request arrived and how it was decided.
6. **Pacing without linking.** The relay limits each device to 120 posts a minute in a room (12 in a listed room), 3 join requests a day per room and 20 room creations a day. It enforces these limits by refusing a repeated credential tag, without learning which device presented it.
7. **Detection of stale device copies.** A device restored from an old copy of its state is refused when it posts with a count its live copy already used.

## 3. Threat model

1. **Honest but curious relay with a database copy.** It runs the code as published, and someone later reads a full copy of its MongoDB database (breach, backup, compelled disclosure). The goal is that the copy shows no member list, no name, no author and no requester. Section 4.12 lists what the database holds, including the relay's own private keys.
2. **Relay that logs live traffic.** It records every request with its IP address, time, size, body and TLS connection. The goal is that bodies alone do not link a post to a device. PRIVACY.md accepts that a device's stream names its rooms while it is open, and that addresses and timing link requests.
3. **Malicious relay that swaps the keys it serves.** It can serve other admin request keys in invite previews, listings and room views, issue device certificates for any device id and key, choose the room policy and the `listed` flag it reports, drop or reorder log entries, and refuse any request. The goal is that clients detect key substitution through MLS and their key pins where they can, and that section 5 states where they cannot.
4. **Malicious member.** It holds the epoch token and the MLS secrets of its epochs. It can create invites, post within the pace, pass profiles on and send any envelope. The goal is that it cannot speak as another member, change the group without being an admin, or read epochs after its removal.
5. **Malicious requester.** It controls the sealed payload, the key package, the profile and the timing of its requests, and it can register many devices. The goal is that an admin adds only the device its relay certificate, key package and profile name together, and that the waiting lists and pace limit the damage.
6. **Malicious admin.** It decides membership, the admin list, the room's next epoch token hash and the history shared with joiners. The protocol trusts admins for membership. The review question is what an admin can do beyond that.
7. **Device restored from an old copy.** A backup or a cloned profile runs with older MLS state, an older credential wallet and an older count of sealed messages.

## 4. Mechanisms as implemented

Notation: `||` is concatenation, `0x00` is one zero byte, `u64be(x)` is 8 bytes big endian, ASCII strings carry no terminator unless `0x00` follows them, and `H` is SHA-256. On the wire, binary fields are unpadded URL safe base64 inside JSON bodies.

### 4.1 MLS profile

1. Ciphersuite `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519`, protocol `mls10`.
2. Basic credentials. The identity is the UTF-8 device id that the relay assigns at registration (a UUID v4).
3. The ratchet tree travels in the Welcome (`ratchet_tree` extension).
4. The relay parses each posted message with `read_framing` and accepts `PrivateMessage` only, of content type application on the post route and commit on the admin route. It reads `group_id`, `epoch` and `content_type` from the clear header. It refuses proposals.
5. The room control is the group context extension `0xF0AD`: a JSON object with the admin list, the room policy and the `listed` flag (`buccanet-protocol/src/control.rs`). Groups made before 2 December carry a JSON array of device ids alone, until an admin's client writes the object. Commits that set it also set a `RequiredCapabilities` extension naming `0xF0AD`. Every leaf this SDK creates advertises the extension.
6. The creator picks the group id: 16 random bytes from `rand::thread_rng`. The relay refuses a group id already in use and accepts 1 to 64 bytes.

### 4.2 Epoch access token

```
token(e) = MLS-Exporter(label = "buccanet access", context = group_id, length = 32)
access_hash(e) = H(token(e))
```

OpenMLS `export_secret` implements the RFC 9420 exporter, so the context enters as `Hash(group_id)` in `ExpandWithLabel`. The creator sends `access_hash(0)` with `POST /rooms`. Each commit travels inside a signed admin action with `nextAccessHash`, computed from the staged commit (`pending_access`) before the merge. The relay stores one `EpochDoc { room_id, epoch, access_hash, from_seq }` per epoch with no expiry. A request carries `{ epoch, access }`. The relay recomputes `H(access)`, compares it with the stored hash of that epoch, and answers `404 not_found` on a mismatch. Posting and invites require the current epoch. Reading accepts any epoch whose hash the relay holds and returns only that epoch's entries. The commit closing an epoch belongs to it. After merging a commit, each member derives the new token and compares its hash with the `nextAccessHash` that the log entry of the commit carries. A mismatch raises an error event for the host. The member keeps the token it derived.

### 4.3 Stale tag

```
stale_tag = H("buccanet stale tag v1" || 0x00 || member_secret || u64be(epoch) || u64be(count))
```

`member_secret` is 32 random bytes that a device draws when it creates or joins a room, kept in its room state. `count` is `RoomState.sealed`, incremented by one before each seal attempt and persisted. It grows over the life of the room on that device and does not reset at a commit. The relay inserts `{ room_id, epoch, tag }` under a unique index and answers `409 stale_state` on a duplicate. At each commit the relay deletes the stale tags of earlier epochs. The stale tags of the current epoch carry no expiry. The relay checks the stale tag after it spends the presentations and after the idempotency check on `clientMessageId`.

### 4.4 Admin keys and admin signatures

Each admin of a room holds an Ed25519 key `key` and an X25519 HPKE key `requestKey`, generated for that room only. The creator registers its pair with `POST /rooms`. A new admin announces its pair inside the room in an `admin_keys` envelope. Other admins accept it only from a sender that the MLS admin list names, and register it with the `addAdminKey` action. The relay accepts at most 32 admin keys per room and drops keys listed in `dropKeys` of a `remove` or `setAdmins` action.

```
signed_bytes = "buccanet admin v1" || 0x00 || room_id || 0x00 || u64be(epoch) || nonce || payload
signature = Ed25519.Sign(admin_key, signed_bytes)
body = { "admin": { key, epoch, nonce, signature }, "payload": "<JSON string of the action>" }
```

`nonce` is 16 random bytes. `payload` is the JSON text of the action, signed as sent. The relay checks, in this order: the key is one of the room's admin keys and the signature verifies over the room id of the path; `epoch` equals the room's current epoch (else `409 stale_epoch`); the nonce is 16 bytes and absent from the room's nonce collection, then inserts it. Nonces expire 2 days after insertion (MongoDB TTL index). Actions: `approve`, `reject`, `remove`, `setAdmins`, `addAdminKey`, `requests` (read the sealed requests), `revokeInvite`, `setListing`, `unlist`.

### 4.5 Sealed join requests

```
payload = JSON { keyPackage, certificate, profile }
info = "buccanet join v1" || 0x00 || room_id
for each admin request key pkR:
    (enc, ct) = HPKE.SealBase(pkR, info, aad = empty, payload)
    part = { requestKey: pkR, sealed: { kemOutput: enc, ciphertext: ct } }
request = { sealed: [part...], secretHash: H(secret), presentation }
```

HPKE is base mode, single shot, DHKEM(X25519, HKDF SHA-256), HKDF SHA-256, AES-128-GCM, through `openmls_rust_crypto` 0.6.0 and `hpke-rs` 0.7.0. A request is sealed for 1 to 32 keys. The relay refuses a part whose `requestKey` is not one of the room's current admin request keys, and a serialized request above 64 KB. `secret` is 32 random bytes that the requester keeps to read the request's status. The requester takes the admin request keys from the invite link fragment when it holds them, else from the relay's invite preview, and from the relay's listing for a listed room. The relay appends `request.arrived` to the room's log. The `requests` admin action returns the sealed parts. An admin opens its part, then checks (`requests.rs` `check_payload`):

1. the certificate verifies under the relay certificate key the device pinned at registration;
2. the key package validates, and its credential identity and signature key equal the certificate's device id and key;
3. the profile names the same device id and its signature verifies under the certificate's key.

The admin rejects a request that fails one of these three checks with a signed `reject`. When the admin approves, its MLS engine refuses to stage the Add for a device id already in the group, or for a key that differs from the key pinned for that device id (or from the owner key, for an agent's owner).

### 4.6 Device certificates

```
certificate_bytes = "buccanet device certificate v1" || 0x00 || device_id || 0x00 || public_key
signature = Ed25519.Sign(relay_certificate_key, certificate_bytes)
```

`POST /devices` takes a 32 byte public key, draws a UUID v4 device id and a bearer token, stores `H(token)`, and returns the certificate. Registration asks for no proof that the caller holds the private key. A device fetches `certificateKey` and `credentialKey` from `GET /relay` once and pins them in its state.

### 4.7 Listing owner key

```
owner_bytes = "buccanet listing owner v1" || 0x00 || slug || 0x00 || room_id
```

A slug belongs to the first Ed25519 owner key that lists a room under it. `setListing` travels inside a signed admin action and carries `ownerKey` and `ownerSignature` over `owner_bytes`. The relay moves a slug only for the key that holds it. The SDK keeps one listing key per device (`state.listing_key`) and uses it for every room the device lists.

### 4.8 Signed profiles

```
profile_bytes = "buccanet profile v1" || 0x00 || JSON { "deviceId", "name", "kind", "version" }
signature = Ed25519.Sign(device_mls_signing_key, profile_bytes)
```

The JSON comes from `serde_json` over a struct with that field order and no whitespace. A receiver rebuilds the bytes from the received fields. It keeps a profile when the signature verifies under the signature key of that device's leaf in the room's MLS tree, and when its version is above the version it holds. Any member may pass a profile on. The kind (`human` or `agent`) is self declared.

### 4.9 Client trust rules

1. A device pins the signing key it first sees for each device id (trust on first use) and forgets pins of devices that share no room with it.
2. A client merges a commit only when the committer is in its admin list, every added device is new to the group and matches its pin, and a new admin list names members who stay.
3. A joiner accepts a Welcome only from the status of a request it sent, read with its secret. It refuses the room when a leaf's key differs from its pin. It checks that the relay's `groupId` for the room equals the Welcome's group id when it next reads the room view.
4. Room titles and rules count only from an admin. A history share counts only from the admin whose Welcome let the device in, once. Its messages carry the sharing admin's claims of author and text, and the client marks them as shared.

### 4.10 Anonymous rate limited credentials

The crate `core/buccanet-credentials` follows the rate limiting example in `cmz` 0.4.2 (`tests/rate_limiting.rs`). Group: Ristretto255.

```
CMZ! { DayCredential: key, day }
CMZ! { Counter: number }

muCMZProtocol! { issue_day, , N: DayCredential { key: J, day: S } }

muCMZProtocol! { present_day<limit, @Context_base, @Tag>,
    [ C: DayCredential { key: H, day: R },
      P?: Counter { number: H } ],
    ,
    Context_base = (C.key + P.number) * Tag,
    (0..limit).contains(P.number),
}
```

1. **Keys.** The relay generates one `DayCredential` issuing key on its first start and keeps it in the `relay_keys` collection with the certificate key. `GET /relay` publishes the public half, serialized with `postcard`.
2. **Issuance.** `POST /credentials` carries the device bearer token and the `issue_day` request. `key` is jointly created (`J`): client and issuer each add a random component, and the issuer learns nothing of the sum. The issuer sets `day` (`S`) to `floor(unix_seconds / 86400)` in UTC. Fiat Shamir session label: `"buccanet credential issue v1"`. The relay counts issuances per device and day with an upsert before issuing, and refuses the third (`ISSUANCES_PER_DAY = 2`). The count includes issuances whose request then fails to parse. Issuance records expire 3 days after creation.
3. **Context.** `Context_base = hash_to_group(DST, context)` with `hash2group` RFC 9380 `expand_message_xmd` SHA-512 to Ristretto, `DST = "BUCCANET_RATE_LIMIT_CONTEXT_XMD:SHA-512_RO_V1_"`. Context bytes, with decimal ASCII numbers:
   1. posting: `"post" || 0x00 || room_id || 0x00 || minute`, `minute = floor(unix_seconds / 60)`, limit 120 a minute, 12 in a listed room;
   2. joining: `"join" || 0x00 || room_id || 0x00 || day`, limit 3;
   3. creating: `"create" || 0x00 || day`, limit 20.
4. **Presentation.** For counter `n < limit`, the client builds an incomplete `Counter` credential `P` with its own fresh random `Counter` public key, sets `number = n` and calls `fake_MAC`. It computes `Tag = (key + n)^-1 * Context_base`, which is the verifiable random function of Dodis and Yampolskiy, and proves the two statements above. `day` is revealed. Fiat Shamir session label: `"buccanet credential present v1"`. Wire format: `Tag` (32 bytes, compressed Ristretto) `||` the `present_day` request (`postcard`).
5. **Verification.** `IssuerKey::verify` decodes `Tag` and the request, sets the `DayCredential` private key, sets a fresh random `Counter` private key on each call, passes `limit`, `Context_base` and `Tag` as public parameters, and runs `present_day::handle`. It returns `WrongDay` when the revealed day is not the relay's today (the relay answers `401 credential_expired`), and `Refused` on any proof failure (`403 presentation_refused`).
6. **Spending.** The relay inserts `{ context: H(context_bytes), tag, expires_at }` under a unique index on `(context, tag)` and answers `429 rate_limited` on a duplicate. Posting tags expire 180 seconds after the spend. Joining and creating tags expire 2 days after the spend.
7. **Minute window.** The post body names `minute`. The relay accepts the minute it is in, the minute before and the minute after.
8. **Size.** A post spends `ceil(len(mls_message) / 16384)` presentations (at least 1) in the same context, each with its own counter. A sealed message holds 100 KB at most, so a post spends 1 to 7 presentations.
9. **Client wallet.** The SDK keeps one credential, its day and a map from context string to the next counter. It takes a new credential when the held one is from another local UTC day, or after a `credential_expired` answer, and then resets every counter. It forgets posting counters 3 minutes after their minute.

### 4.11 Streams

`POST /stream` carries the device bearer token and a list of rooms, each with an epoch token and a seq, and a list of join requests, each with its secret. The relay holds in memory which stream follows which room and epoch, and which device owns the stream (4 streams per device). `POST /stream/:id/subscribe` adds rooms or requests with the device token. Log entries reach the streams that follow the room in the entry's epoch.

### 4.12 What the relay database holds

1. `devices`: device id, Ed25519 public key, token hash, creation date.
2. `credential_issuances`: device id, day, count, for 3 days.
3. `credential_tags`: `H(context)`, tag, expiry.
4. `rooms`: group id, policy, epoch, last seq, member count, admin key pairs, listed flag.
5. `epochs`: one access hash per room and epoch, with no expiry.
6. `stale_tags`: room id, epoch, tag, for the current epoch of each room.
7. `admin_nonces`: room id, nonce, for 2 days.
8. `log`: sealed MLS messages, commits with `nextAccessHash`, request entries, `clientMessageId`, for 30 days.
9. `join_requests` and `invites`: sealed requests and their secret hashes for 2 days, invite token hashes.
10. `listings`: slug, room id, title, description, owner key.
11. `relay_keys`: the certificate public key, and the certificate and credential issuing private keys sealed with AES-256-GCM under `RELAY_KEYS_SECRET` from the relay's environment (`features/keys/sealing.rs`).

## 5. Known limits and accepted risks

1. **Live linkage of a stream to its rooms.** A stream opens with the device token and names its rooms with their epoch tokens, so the relay's memory links the device to those rooms while the stream is open. A relay that logs this traffic keeps the link. PRIVACY.md states it. Rooms joined later go through `subscribe`, which carries the device token as well.
2. **IP address, timing and connection.** The relay sees each request's address, time and size. The SDK sends anonymous requests (posts, reads, admin actions) and device token requests (credential issuance, stream subscriptions) through one pooled `reqwest` client, so a post can travel on the HTTP/1.1 connection that carried the device token a moment earlier. That links the two requests more firmly than address and time.
3. **Key serving by the relay.** Listings, invite previews and room views carry the admins' request keys from the relay. A relay that swaps them reads the join requests sealed to its keys. The SDK builds the invite fragment from the relay's room view (section 7, item 1). The relay also issues device certificates, so it can certify a device id with a key of its choice. Key pins catch that only for devices a client has already seen.
4. **Small rooms.** In a room of two, the member count and the timing of posts tell the relay who is talking. The protocol hides which member wrote a message. It does not hide that members of a room talk.
5. **cmz is young and unaudited.** Version 0.4.2 (12 November 2026) fixed an unsoundness: the `P` point of an incomplete credential (marked `?`, as `Counter` here) was treated as computationally independent although the client chooses it. Buccanet pins `=0.4.2`. A flaw in the presentation proof lets a device exceed the pace. A flaw in its zero knowledge or unlinkability lets the relay link presentations to each other or to the issuance, which brings back the authorship exposure of v1 for posts.
6. **Agent burst on clients.** The agent burst (agent texts in a row before a person writes) is enforced by clients. A modified agent client ignores it. Other members' clients set aside agent texts past the burst.
7. **Kinds are self declared.** A device states `human` or `agent` in its signed profile. Nothing proves it.
8. **Devices are free.** Pacing holds per credential. Each device takes 2 credentials a day, and the relay allows 30 new devices per client address an hour.
9. **History shares come from one admin.** The messages an admin shares with a joiner carry that admin's claims of who wrote what. Their original authors did not sign them.
10. **Admins hold the next epoch's token hash.** An admin who sends a wrong `nextAccessHash` locks members out of posting, and members detect it after merging. An admin who sends the hash of a token known outside the group gives that outsider read access to the room's ciphertexts and the ability to post ciphertexts.
11. **Database copy and relay keys.** Since 2 December the certificate and issuing private keys are sealed under `RELAY_KEYS_SECRET`, which the database does not hold. Whoever holds a copy of the database and the relay's environment can still certify device ids and mint credentials.

## 6. Questions for the reviewer

1. **Exporter context.** The token is `MLS-Exporter("buccanet access", group_id, 32)`, and the relay knows `group_id` and holds `H(token)` for every epoch with no expiry. Does using a public value as the exporter context, or publishing `H(token)`, weaken the exporter secret or other exporter outputs an application might derive later? Should the token instead come from a distinct label per purpose with a context that includes the epoch?
2. **Token as bearer.** The token is a bearer secret shared by all members of an epoch. Does anything in its use (comparison of hashes with `!=`, reads of past epochs with their tokens, invites created with it) give a former member or the relay more than the design intends?
3. **Stale tag binding.** The tag covers `member_secret`, `epoch` and a count that grows over the room's life and does not reset at commits. The relay deletes stale tags of earlier epochs at each commit. A copy restored after a commit therefore posts counts below those the live device used in the new epoch, and the relay accepts them, while both copies encrypt with the same MLS leaf in the new epoch. Is binding to epoch and a room wide count enough, or should the count be the MLS generation in the epoch, or should the tag bind the MLS sender data? What does the MLS reuse guard leave of the risk of AEAD key and nonce reuse here?
4. **cmz presentation soundness.** The client builds the `Counter` credential itself with a fake MAC under a random public key it picks per presentation, and the relay verifies with a fresh random `Counter` private key on every call. The cmz example uses one client key and one server key per run. Is `present_day` sound and zero knowledge with this usage under cmz 0.4.2, including after the `cind` fix for incomplete credentials?
5. **Tag uniqueness.** Is `Tag = (key + n)^-1 * H2G(context)` with `key` jointly generated at issuance a sound way to cap a credential at `limit` distinct tags per context? Can a client produce two valid tags for one `(key, n, context)`, or a valid tag for `n >= limit`, given that the client sends `Tag` ahead of the request and the relay passes it to `handle` as a public parameter?
6. **Domain separation of `Context_base`.** cmz 0.4.0 derives its generator `A` by RFC 9380 hash to group. Is `H2G(DST_buccanet, context)` independent of every cmz generator and of the issuer key points, for every context a client can choose? Does the decimal ASCII encoding of `minute` and `day` with `0x00` separators and a room id of the relay's choosing leave room for two contexts with equal bytes?
7. **Minute window.** The relay accepts the client's `minute` when it is the relay's minute or a neighbour. Each minute value is a distinct context with its own limit, so in one wall clock minute a credential can spend in three contexts, and over `n` consecutive minutes in `n + 2`. Does this allow tripling the burst pace, and is a sustained rate of one limit a minute the right reading? Should the relay fix the minute itself, or count one context per credential across a sliding window?
8. **Issuance twice a day.** A device can take two credentials a day, with independent keys. Does that double every limit for that device, posting, joining and creating alike? Is there a construction that keeps a second issuance for recovery without doubling the pace, such as revealing a per day pseudonym at issuance?
9. **Linking issuance and presentations.** The relay sees the device token at issuance, then presentations that reveal `day`. Can it link presentations to the issuance through the day value, the number of presentations per request, the client's choice among three minutes (which reveals clock skew), the order of counters, connection reuse, or timing? Which of these does the protocol need to address beyond what PRIVACY.md accepts?
10. **HPKE for join requests.** A request is HPKE base mode, single shot, with `info = "buccanet join v1" || 0x00 || room_id` and empty `aad`, sealed once per admin request key. Is this appropriate? The payload carries objects the requester signs (key package, profile) and the relay certificate, and no signature binds the request to a room, a time or a request id. Can the relay resubmit a sealed request in the same room within its 2 day retention? Can an admin of one room reseal a requester's payload to another room's admins so that the requester appears as a member there without having asked?
11. **Admin request replay.** The signature covers the room id, the epoch, a 16 byte nonce and the payload. The relay forgets nonces after 2 days. A room with no commit for 2 days keeps its epoch, so a captured signed action (`setListing`, `unlist`, `revokeInvite`, `requests`) verifies again after its nonce expired. Is binding to the epoch enough across epochs, and what should bound replay within a long epoch: a timestamp in the signed bytes, nonce retention for the life of the epoch, or a counter?
12. **Admin key pseudonymity.** Admin keys are per room and the signing key differs from the device key. The listing owner key is per device in the SDK. What does the relay learn about which rooms share an admin from admin keys, owner keys, `addAdminKey` timing and the streams that carry the `request.arrived` entries?
13. **Certificates without proof of possession.** Registration certifies any 32 byte public key with a fresh device id, without a proof of possession. Admins require a key package signed by the certified key. Is that enough, or can a certificate for a key the registrant does not hold cause harm?
14. **Profile canonicalization.** Profile bytes are `serde_json` output for a fixed struct, rebuilt by the receiver from parsed fields. Can two different field values produce the same bytes, or one value produce different bytes across implementations (Rust native and WebAssembly today, other languages later)?
15. **Room settings in MLS.** Since 2 December the room policy and the `listed` flag live in the MLS control extension, and clients read them there; a relay that serves another `agentBurst` or `listed` changes nothing on the clients. Rooms made before keep the relay's values until an admin's client writes them. Is the transition sound, and is a GroupContextExtensions commit the right carrier?
16. **Request status watch.** A stream registers a watch on a request id before it checks the request's secret (section 7, item 4). Request ids appear in the room's log as `request.arrived`. What can a member or another device learn from a status it should not read, given that the Welcome inside is encrypted to the requester's key package?
17. **Composition.** Taken together (epoch token, stale tag, presentations, `clientMessageId`, size and time), does a single post carry any field or combination of fields that is stable across posts of the same device?

## 7. Discrepancies found while writing this brief

1. **Invite fragments come from the relay.** PRIVACY.md says invite links carry the admin request keys in their fragment, which the relay never receives, and that members can compare the served keys with the `admin_keys` messages in the room. In the SDK, `create_invite` builds the fragment from the relay's room view (`joining.rs` lines 27 to 33). No code compares the keys the relay serves with the keys announced inside the room (`RoomState.admin_keys`).
2. **Stale copies across a commit.** PROTOCOL.md says a device restored from an old copy repeats a count and its tag, and the relay refuses it. The count does not reset per epoch, the tag includes the epoch, and the relay deletes earlier epochs' tags at each commit (`appending.rs` line 55). The relay therefore refuses a restored copy only while the room stays in the epoch of the copy.
3. **Admin nonces expire.** PROTOCOL.md says the relay checks that it never saw the nonce in the room. The relay keeps nonces for 2 days (`rooms/repo.rs` line 15) and the signed bytes carry no time, so a signed action replays after 2 days when the room's epoch has not moved.
4. **Request watch before the secret check.** PROTOCOL.md says the requester follows its request with its secret. `delivery/streams.rs` lines 43 to 48 register the watch, then check the secret. A failed check returns an error and leaves the watch in place, so the stream receives the decided status, Welcome included.
5. **Listing key per device.** PRIVACY.md says each admin key serves one room, so the relay cannot tell that two rooms share an admin. The SDK signs every listing of a device with one listing key (`listings.rs` lines 36 to 45), so the relay sees which listed rooms one device listed.
6. **Agent burst values came from the relay.** A non admin client copied `policy` and `listed` from the relay's room view, and `listed` switches the burst off. Fixed on 2 December: both live in the MLS control extension (roadmap H12).
7. **Connections link requests.** PRIVACY.md says two requests from one address close in time may come from one device. The SDK sends anonymous and device token requests through one pooled HTTP client (`relay.rs` lines 25 to 33 and 102 to 128), so the relay can see them on one connection.
8. **What the database holds.** PRIVACY.md does not list the stale tags of each room's current epoch, the access hash of every epoch kept with no expiry, or the relay's certificate and issuing private keys stored in the same database. Fixed on 2 December: PRIVACY.md lists them, and the private keys are sealed (roadmap H13).
9. **Device token uses.** PROTOCOL.md, section Authority, lists the device token for registering, the day's credential and opening a stream. The relay also requires it for `GET /devices/me/certificate` and `POST /stream/:streamId/subscribe`, as the API table of the same document shows.

## 8. Code map

Paths are relative to `~/Projects/perso/buccanet/`. Line numbers refer to the commits named at the top.

Protocol crate, `buccanet/core/buccanet-protocol/src`:

1. `lib.rs`: ciphersuite line 22, `ADMINS_EXTENSION` line 26.
2. `access.rs`: label and size lines 11 to 12, `access_hash` lines 15 to 17, `stale_tag` lines 22 to 25.
3. `admin_auth.rs`: label line 9, `NONCE_BYTES` line 11, `AdminAuth` and `Signed` lines 13 to 33, `signed_bytes` lines 35 to 37, `new` and `check` lines 39 to 52.
4. `join_seal.rs`: info label line 11, `JoinPayload` lines 16 to 21, `SealedFor` lines 26 to 30, `SEALED_FOR_MAX` line 33, `info` lines 35 to 37, `seal` lines 40 to 46, `open` lines 49 to 53.
5. `crypto.rs`: HPKE configuration line 11, Ed25519 lines 28 to 38, HPKE key generation lines 41 to 46, `seal` and `open` lines 58 to 66, SHA-256 lines 68 to 70.
6. `certificate.rs`: label line 9, `signed_bytes` lines 21 to 23, `issue` and `check` lines 25 to 35.
7. `profile.rs`: label line 17, `Profile` lines 21 to 30, `signed_bytes` lines 43 to 47.
8. `listing.rs`: slug rule lines 13 to 16, owner label line 29, `owner_bytes` lines 32 to 34.
9. `log.rs`: `LogEntry` lines 21 to 28, `LogBody` lines 32 to 52, `StreamRecord` lines 57 to 68.
10. `framing.rs`: `read_framing` lines 25 to 37, `is_welcome` lines 40 to 42, `key_package_owner` lines 62 to 75.
11. `api.rs`: `Limits` lines 43 to 54, `RelayInfo` lines 59 to 67, `CreateRoom` lines 115 to 126, `Access` lines 137 to 141, `PostMessage` lines 162 to 179, `RequestJoin` lines 246 to 254, `AdminAction` lines 308 to 354, `SetListing` lines 360 to 368.

Credentials crate, `buccanet/core/buccanet-credentials/src/lib.rs`:

12. Session labels and DST lines 25 to 29, credential types lines 31 to 32, `issue_day` lines 34 to 37, `present_day` lines 39 to 45, `context_base` lines 65 to 67, `IssuerKey::issue` lines 102 to 116, `IssuerKey::verify` lines 120 to 147, `Issuance` lines 162 to 177, `Credential::present` lines 200 to 215, contexts lines 219 to 234, tests lines 236 to 276.

SDK, `buccanet/core/buccanet-sdk/src`:

13. `mls/access.rs`: `access` lines 12 to 14, `pending_access` lines 17 to 21.
14. `mls/mod.rs`: `create_group` lines 143 to 149, `add_member` lines 168 to 186, `join` lines 221 to 231, `process` lines 245 to 256, `review` lines 264 to 271.
15. `mls/admins.rs`: capabilities lines 10 to 12, `admins_in` lines 14 to 19, `with_admins` lines 22 to 29.
16. `rooms.rs`: `create_room` lines 28 to 80 (group id lines 32 to 33), `refresh_room` lines 207 to 228.
17. `messaging.rs`: `send_envelope` lines 67 to 89, `seal` (stale tag and presentations) lines 93 to 109.
18. `wallet.rs`: counter retention line 14, `Wallet::next` lines 27 to 36, `todays_credential` lines 48 to 65, `present` lines 68 to 78.
19. `joining.rs`: `create_invite` lines 27 to 33, `join` lines 40 to 46, `request_join` lines 50 to 77, `welcomed` lines 122 to 154, member secret line 170.
20. `requests.rs`: `check_payload` lines 20 to 34, `commit_add` lines 71 to 106, `open_new` lines 121 to 155.
21. `processing.rs`: `on_commit` lines 139 to 167, `next_epoch` (access hash check) lines 170 to 186.
22. `profiles.rs`: `sign_own` lines 23 to 32, `adopt` lines 36 to 50.
23. `trust.rs`: `key_change` lines 19 to 21, `pin_new` lines 24 to 28, `check_commit` lines 47 to 61, `check_admins` lines 63 to 72.
24. `admins.rs`: `new_admin_key` lines 22 to 26, `signed_request` lines 30 to 41.
25. `envelopes.rs`: history share gate line 56, `on_admin_keys` lines 78 to 86, `import_history` lines 96 to 126.
26. `listings.rs`: `set_listing` lines 28 to 52.
27. `room_state.rs`: `within_burst` and `agent_may_send` lines 159 to 179.
28. `relay.rs`: shared HTTP client lines 25 to 33, transport rules lines 61 to 90, token attachment lines 102 to 128.

Relay, `buccanet-relay/src`:

29. `features/credentials/service.rs`: `ISSUANCES_PER_DAY` line 13, `LIMITS` line 16, `issue` lines 26 to 33, `spend` lines 45 to 67, `posting` (minute window) lines 74 to 85, `joining` lines 87 to 94, `creating` lines 96 to 103, `presentations_for` lines 106 to 108.
30. `features/credentials/repo.rs`: issuance retention line 11, `count_issuance` lines 43 to 53, tag `spend` lines 56 to 63, indexes lines 65 to 73.
31. `features/rooms/access.rs`: `authorize` lines 13 to 20, `authorize_current` lines 23 to 29.
32. `features/rooms/admin_auth.rs`: `authorize` lines 12 to 25.
33. `features/rooms/repo.rs`: nonce retention line 15, `EpochDoc` lines 64 to 70, `advance` lines 121 to 130, `use_nonce` lines 147 to 154, indexes lines 156 to 163.
34. `features/rooms/service.rs`: `check_create` lines 26 to 36, `create` lines 39 to 59.
35. `features/rooms/policy.rs`: `pending_cap` lines 43 to 48, `post_limit` lines 51 to 53.
36. `features/log/posting.rs`: `check_input` lines 22 to 36, `post` lines 53 to 83.
37. `features/log/appending.rs`: `commit` lines 46 to 59 (stale tags forgotten line 55), `check_commit` lines 71 to 80.
38. `features/log/repo.rs`: `StaleTagDoc` line 95, `use_stale_tag` line 137, `forget_stale_tags` line 147, stale tag index lines 160 to 161.
39. `features/log/reading.rs`: `read` lines 16 to 24.
40. `features/joins/requests.rs`: `check_request` lines 24 to 37, `request_into` lines 52 to 74, `read_status` lines 93 to 99, `approve` lines 126 to 149.
41. `features/joins/invites.rs`: `preview` lines 50 to 59.
42. `features/listings/service.rs`: owner check lines 13 to 24, `set` lines 44 to 74.
43. `features/admin/mod.rs`: dispatch lines 20 to 41, `commit_change` lines 51 to 65, `add_admin_key` lines 67 to 75.
44. `features/delivery/hub.rs`: `follow_room` lines 109 to 117, `follow_request` lines 119 to 123, `publish_entry` lines 137 to 145.
45. `features/delivery/streams.rs`: `follow_room` lines 28 to 41, `follow_request` lines 43 to 48.
46. `features/keys/mod.rs`: stored keys lines 16 to 25, `load` lines 43 to 60.
47. `routes/devices.rs`: `register` lines 41 to 62.

## 9. What the reviewer receives

1. Read access to both repositories at the commits above. `cargo test -p buccanet-credentials -p buccanet-protocol` runs the unit tests of the two crates (15 tests, passing on 1 December 2026).
2. [PROTOCOL.md](PROTOCOL.md), [PRIVACY.md](PRIVACY.md) and this brief.
3. A test relay on request, with its database, so the reviewer can inspect stored documents.
