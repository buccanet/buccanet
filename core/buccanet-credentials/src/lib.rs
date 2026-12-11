//! Anonymous rate limited credentials: keyed verification credentials (µCMZ, through the `cmz`
//! crate) used the way Privacy Pass's rate limited credentials are.
//!
//! Once a day a device obtains a credential from its relay. With it, the device proves that it
//! stays under a limit in a context, such as posting in one room during one minute, without the
//! relay learning which device it is: presentations cannot be linked to each other or to the
//! issuance. Each presentation hides a counter below the limit and carries a tag that repeats only
//! when one credential presents the same counter in the same context, so the relay refuses a
//! device past its limit by refusing a tag it already saw.

// The cmz macros name group elements in capitals and repeat a bound their traits imply.
#![allow(non_snake_case, clippy::implied_bounds_in_impls)]

use cmz::*;
use curve25519_dalek::ristretto::RistrettoPoint;
use curve25519_dalek::scalar::Scalar;
use group::{Group, GroupEncoding};
use hash2group::FromHash;
use hash2group::rfc9380::ExpandMsgXmd;
use rand::{CryptoRng, Rng};
use sha2_11::Sha512;

type G = RistrettoPoint;

const ISSUE_SESSION: &[u8] = b"buccanet credential issue v1";
const PRESENT_SESSION: &[u8] = b"buccanet credential present v1";
const CONTEXT_DST: &[u8] = b"BUCCANET_RATE_LIMIT_CONTEXT_XMD:SHA-512_RO_V1_";
/// Bytes of a presentation's tag, which leads every presentation.
pub const TAG_BYTES: usize = 32;

CMZ! { DayCredential: key, day }
CMZ! { Counter: number }

muCMZProtocol! { issue_day,
    ,
    N: DayCredential { key: J, day: S },
}

muCMZProtocol! { present_day<limit, @Context_base, @Tag>,
    [ C: DayCredential { key: H, day: R },
      P?: Counter { number: H } ],
    ,
    Context_base = (C.key + P.number) * Tag,
    (0..limit).contains(P.number),
}

#[derive(Debug, thiserror::Error)]
pub enum CredentialError {
    #[error("the credential bytes are not valid")]
    Malformed,
    #[error("the proof does not check out")]
    Refused,
    #[error("the counter {0} is not below the limit {1}")]
    OverLimit(u32, u32),
    #[error("the credential is for another day")]
    WrongDay,
}

impl From<CMZError> for CredentialError {
    fn from(_: CMZError) -> Self {
        CredentialError::Refused
    }
}

fn context_base(context: &[u8]) -> G {
    <G as FromHash<ExpandMsgXmd<Sha512>>>::from_hash(CONTEXT_DST, context)
}

fn encode<T: serde::Serialize>(value: &T) -> Vec<u8> {
    postcard::to_allocvec(value).expect("credential values serialize")
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, CredentialError> {
    postcard::from_bytes(bytes).map_err(|_| CredentialError::Malformed)
}

/// The relay's secret issuing key. Keep it with the relay's other keys.
pub struct IssuerKey(CMZPrivkey<G>);

/// The public half, which devices fetch to request credentials.
#[derive(Clone)]
pub struct IssuerPublic(CMZPubkey<G>);

impl IssuerKey {
    pub fn generate() -> Self {
        Self(DayCredential::mucmz_gen_keys(&mut rand::rng()).0)
    }

    pub fn public(&self) -> IssuerPublic {
        IssuerPublic(DayCredential::using_privkey(&self.0).get_pubkey().clone())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        encode(&self.0)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CredentialError> {
        decode(bytes).map(Self)
    }

    /// Answers a device's issuance request with a credential for `day`.
    pub fn issue(&self, request: &[u8], day: u64) -> Result<Vec<u8>, CredentialError> {
        let request = issue_day::Request::try_from(request).map_err(|_| CredentialError::Malformed)?;
        let (reply, _) = issue_day::handle(
            &mut rand::rng(),
            ISSUE_SESSION,
            request,
            |N: &mut DayCredential| {
                N.set_privkey(&self.0);
                N.day = Some(Scalar::from(day));
                Ok(())
            },
            |_: &DayCredential| Ok(()),
        )?;
        Ok(reply.as_bytes())
    }

    /// Checks a presentation made today in `context` under `limit`, and returns its tag. The
    /// caller refuses a tag it already holds for the context.
    pub fn verify(&self, presentation: &[u8], context: &[u8], limit: u32, day: u64) -> Result<[u8; TAG_BYTES], CredentialError> {
        if presentation.len() <= TAG_BYTES {
            return Err(CredentialError::Malformed);
        }
        let (tag_bytes, request) = presentation.split_at(TAG_BYTES);
        let tag: [u8; TAG_BYTES] = tag_bytes.try_into().map_err(|_| CredentialError::Malformed)?;
        let Tag = Option::<G>::from(G::from_bytes(&tag)).ok_or(CredentialError::Malformed)?;
        let request = present_day::Request::try_from(request).map_err(|_| CredentialError::Malformed)?;
        let today = Scalar::from(day);
        let mut wrong_day = false;
        let result = present_day::handle(
            &mut rand::rng(),
            PRESENT_SESSION,
            request,
            |C: &mut DayCredential, P: &mut Counter| {
                C.set_privkey(&self.0);
                P.set_privkey(&Counter::mucmz_gen_keys(&mut rand::rng()).0);
                wrong_day = C.day != Some(today);
                Ok(present_day::Params { limit: limit.into(), Context_base: context_base(context), Tag })
            },
            |_: &DayCredential, _: &Counter| Ok(()),
        );
        if wrong_day {
            return Err(CredentialError::WrongDay);
        }
        result?;
        Ok(tag)
    }
}

impl IssuerPublic {
    pub fn to_bytes(&self) -> Vec<u8> {
        encode(&self.0)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CredentialError> {
        decode(bytes).map(Self)
    }
}

/// An issuance in progress on the device: send [`Issuance::request`], then finish it with the
/// relay's reply.
pub struct Issuance {
    pub request: Vec<u8>,
    state: issue_day::ClientState,
}

impl Issuance {
    pub fn start(public: &IssuerPublic) -> Result<Self, CredentialError> {
        let (request, state) = issue_day::prepare(&mut rand::rng(), ISSUE_SESSION, DayCredential::using_pubkey(&public.0))?;
        Ok(Self { request: request.as_bytes(), state })
    }

    pub fn finish(self, reply: &[u8]) -> Result<Credential, CredentialError> {
        let reply = issue_day::Reply::try_from(reply).map_err(|_| CredentialError::Malformed)?;
        self.state.finalize(reply).map(Credential).map_err(|_| CredentialError::Refused)
    }
}

/// A device's credential for one day. Its attributes are secret: keep it with the device's
/// state. A device never holds the issuing key, so the serialized form carries none.
#[derive(Clone)]
pub struct Credential(DayCredential);

impl Credential {
    pub fn to_bytes(&self) -> Vec<u8> {
        encode(&self.0)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CredentialError> {
        decode(bytes).map(Self)
    }

    /// True when the credential was issued for `day`.
    pub fn is_for(&self, day: u64) -> bool {
        self.0.day == Some(Scalar::from(day))
    }

    /// Proves, in `context`, that `counter` is below `limit`. Present each counter once per
    /// context: a second presentation of the same counter repeats its tag and is refused.
    pub fn present(&self, context: &[u8], counter: u32, limit: u32) -> Result<Vec<u8>, CredentialError> {
        if counter >= limit {
            return Err(CredentialError::OverLimit(counter, limit));
        }
        let key = self.0.key.ok_or(CredentialError::Malformed)?;
        let rng = &mut rand::rng();
        let (_, counter_public) = Counter::mucmz_gen_keys(rng);
        let mut P = Counter::using_pubkey(&counter_public);
        P.number = Some(Scalar::from(counter));
        P.fake_MAC(rng);
        let base = context_base(context);
        let Tag = (key + Scalar::from(counter)).invert() * base;
        let params = present_day::Params { limit: limit.into(), Context_base: base, Tag };
        let (request, _) = present_day::prepare(rng, PRESENT_SESSION, &self.0, &P, &params)?;
        Ok([Tag.to_bytes().as_slice(), request.as_bytes().as_slice()].concat())
    }
}

/// The contexts a relay counts presentations in.
pub mod context {
    /// Posting in a room during one minute (Unix time divided by 60).
    pub fn post(room_id: &str, minute: u64) -> Vec<u8> {
        format!("post\0{room_id}\0{minute}").into_bytes()
    }

    /// Posting the chunks of attachments in a room during one minute.
    pub fn media(room_id: &str, minute: u64) -> Vec<u8> {
        format!("media\0{room_id}\0{minute}").into_bytes()
    }

    /// Asking to join a room during one day.
    pub fn join(room_id: &str, day: u64) -> Vec<u8> {
        format!("join\0{room_id}\0{day}").into_bytes()
    }

    /// Creating rooms during one day.
    pub fn create(day: u64) -> Vec<u8> {
        format!("create\0{day}").into_bytes()
    }

    /// Opening mailboxes during one day.
    pub fn mailbox(day: u64) -> Vec<u8> {
        format!("mailbox\0{day}").into_bytes()
    }

    /// Posting letters to one mailbox, named by its id in base64, during one day.
    pub fn letter(mailbox_id: &str, day: u64) -> Vec<u8> {
        format!("letter\0{mailbox_id}\0{day}").into_bytes()
    }

    /// Leaving one time friend names during one day.
    pub fn handle(day: u64) -> Vec<u8> {
        format!("handle\0{day}").into_bytes()
    }

    /// Claiming one time friend names during one day.
    pub fn handle_claim(day: u64) -> Vec<u8> {
        format!("claim\0{day}").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn credential(issuer: &IssuerKey, day: u64) -> Credential {
        let issuance = Issuance::start(&issuer.public()).unwrap();
        let reply = issuer.issue(&issuance.request, day).unwrap();
        issuance.finish(&reply).unwrap()
    }

    #[test]
    fn presentations_stay_under_the_limit_and_repeat_their_tag_only_for_the_same_counter() {
        let issuer = IssuerKey::from_bytes(&IssuerKey::generate().to_bytes()).unwrap();
        let held = Credential::from_bytes(&credential(&issuer, 20_000).to_bytes()).unwrap();
        assert!(held.is_for(20_000));
        let room = context::post("room", 7);
        let first = issuer.verify(&held.present(&room, 0, 3).unwrap(), &room, 3, 20_000).unwrap();
        let again = issuer.verify(&held.present(&room, 0, 3).unwrap(), &room, 3, 20_000).unwrap();
        let second = issuer.verify(&held.present(&room, 1, 3).unwrap(), &room, 3, 20_000).unwrap();
        assert_eq!(first, again);
        assert_ne!(first, second);
        assert!(matches!(held.present(&room, 3, 3), Err(CredentialError::OverLimit(3, 3))));

        let elsewhere = context::post("room", 8);
        assert_ne!(issuer.verify(&held.present(&elsewhere, 0, 3).unwrap(), &elsewhere, 3, 20_000).unwrap(), first);
        assert!(issuer.verify(&held.present(&room, 0, 3).unwrap(), &elsewhere, 3, 20_000).is_err());
        assert!(issuer.verify(&held.present(&room, 2, 3).unwrap(), &room, 2, 20_000).is_err());
        assert!(matches!(issuer.verify(&held.present(&room, 2, 3).unwrap(), &room, 3, 20_001), Err(CredentialError::WrongDay)));
    }

    #[test]
    fn two_devices_get_different_tags_and_a_foreign_issuer_is_refused() {
        let issuer = IssuerKey::generate();
        let (ada, bob) = (credential(&issuer, 5), credential(&issuer, 5));
        let room = context::post("room", 1);
        let tag = |held: &Credential| issuer.verify(&held.present(&room, 0, 2).unwrap(), &room, 2, 5).unwrap();
        assert_ne!(tag(&ada), tag(&bob));
        let stranger = credential(&IssuerKey::generate(), 5);
        assert!(issuer.verify(&stranger.present(&room, 0, 2).unwrap(), &room, 2, 5).is_err());
    }
}
