//! Buccanet protocol v2.
//!
//! Everything a client and a relay must agree on: the HTTP bodies, a room's log, the
//! plaintext envelope carried inside MLS application messages, sealed join requests, and the
//! MLS framing fields a relay reads without keys. The relay learns no member list, no name and
//! no author: see `docs/PRIVACY.md`.

pub mod access;
pub mod admin_auth;
pub mod api;
pub mod b64;
pub mod certificate;
pub mod control;
pub mod crypto;
pub mod devices;
pub mod envelope;
pub mod framing;
pub mod gathering;
pub mod handle;
pub mod handover;
pub mod join_seal;
pub mod kind;
pub mod letter;
pub mod listing;
pub mod log;
pub mod mailbox;
pub mod media;
pub mod message;
pub mod mutation;
pub mod person;
pub mod photo;
pub mod profile;
pub mod report;
pub mod signal;
pub mod wake;

/// The only MLS ciphersuite Buccanet accepts.
pub const CIPHERSUITE: openmls::prelude::Ciphersuite = openmls::prelude::Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

/// MLS group context extension carrying the room's admins, policy and listing (`control.rs`).
/// Groups without it have one admin, their creator, and take their settings from the relay.
pub const ADMINS_EXTENSION: u16 = 0xF0AD;

/// MLS group context extension carrying the kind of a direct chat or of a person's devices
/// (`kind.rs`). Ordinary groups do not have it.
pub const ROOM_KIND_EXTENSION: u16 = 0xF0AE;

/// The revision of protocol v2 this client speaks, sent with every request in `REVISION_HEADER`.
/// A relay answers `426 upgrade_required` to a client below the oldest revision it accepts, which
/// a request without the header is. Revision 1 carries the room settings in MLS (`control.rs`);
/// revision 2 adds signals (`signal.rs`) and room kinds (`kind.rs`).
pub const REVISION: u32 = 2;
pub const REVISION_HEADER: &str = "buccanet-revision";

/// Path prefix of every relay route.
pub const API_PREFIX: &str = "/api/v2";
