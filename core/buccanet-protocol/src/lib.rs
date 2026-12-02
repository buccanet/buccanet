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
pub mod envelope;
pub mod framing;
pub mod join_seal;
pub mod listing;
pub mod log;
pub mod profile;

/// The only MLS ciphersuite Buccanet accepts.
pub const CIPHERSUITE: openmls::prelude::Ciphersuite = openmls::prelude::Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

/// MLS group context extension carrying the room's admins, policy and listing (`control.rs`).
/// Groups without it have one admin, their creator, and take their settings from the relay.
pub const ADMINS_EXTENSION: u16 = 0xF0AD;

/// Path prefix of every relay route.
pub const API_PREFIX: &str = "/api/v2";
