//! Handing the admin role on (`buccanet_protocol::handover`): a device that leaves a room it alone
//! administers makes a successor an admin, registers a fresh admin key for it with the relay and
//! seals that key to the successor's person. The successor adopts the key in place of one the
//! relay does not know, so it acts as an admin once the leaving device is gone.

use buccanet_protocol::api::AdminAction;
use buccanet_protocol::envelope::Envelope;
use buccanet_protocol::handover::{self, AdminHandover, HandedKey, RequestPair};

use crate::admins::new_admin_key;
use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::MemberInfo;
use crate::processing::{Action, Outcome};
use crate::room_state::OwnAdminKey;

/// The member a leaving admin hands the role to, and the invite key of its person.
#[derive(Debug, Clone, PartialEq)]
pub struct Successor {
    pub device_id: String,
    pub invite_key: Vec<u8>,
}

impl From<OwnAdminKey> for HandedKey {
    fn from(key: OwnAdminKey) -> Self {
        Self {
            key_private: key.key_private,
            key: key.key,
            request_private: key.request_private,
            request_key: key.request_key,
            inherited: Vec::new(),
        }
    }
}

impl From<HandedKey> for OwnAdminKey {
    fn from(key: HandedKey) -> Self {
        Self { key_private: key.key_private, key: key.key, request_private: key.request_private, request_key: key.request_key }
    }
}

impl crate::room_state::RoomState {
    /// Every request key pair this device opens join requests with: its own, then those handed
    /// over to it.
    pub(crate) fn request_pairs(&self) -> Vec<RequestPair> {
        let own = self.admin_key.iter().map(|key| RequestPair { private: key.request_private.clone(), public: key.request_key.clone() });
        own.chain(self.inherited_request_keys.iter().cloned()).collect()
    }
}

impl Inner {
    /// The invite key of a member's person, this person's own included, once its card is held.
    pub(crate) fn invite_key_of(&self, member: &MemberInfo) -> Option<Vec<u8>> {
        let person_id = member.person_id.as_deref()?;
        if Some(person_id) == self.own_person_id().as_deref() {
            return self.state.person.as_ref().map(|person| person.invite.public.clone());
        }
        self.card_for(person_id).ok().map(|card| card.about.invite_key)
    }

    /// The member `device_id` of a room as a successor: another member whose person's invite key
    /// this device holds, so the admin key handed over opens on their side.
    pub(crate) fn successor_named(&self, room_id: &str, device_id: &str) -> Result<Successor, SdkError> {
        let room = self.room(room_id)?;
        let member = room
            .members
            .iter()
            .find(|member| member.device_id == device_id && member.device_id != self.state.identity.device_id)
            .ok_or_else(|| SdkError::Invalid(format!("{device_id} is not another member of the room")))?;
        let invite_key = self.invite_key_of(member).ok_or_else(|| SdkError::SuccessorNotReady(member.name.clone()))?;
        Ok(Successor { device_id: device_id.to_string(), invite_key })
    }
}

impl Client {
    /// Leaves a room this device alone administers, handing the role to the member
    /// `successor_device_id` first, with an admin key the relay knows, so they act as admin once
    /// this device is gone. `leave_room` answers `last_admin` until a successor is named.
    pub async fn leave_room_handing_over(&self, room_id: &str, successor_device_id: &str) -> Result<(), SdkError> {
        let successor = self.inner.lock().await.successor_named(room_id, successor_device_id)?;
        self.hand_over(room_id, &successor).await?;
        self.announce_leaving(room_id).await
    }

    /// Makes `successor` an admin of the room and hands it an admin key the relay knows.
    pub(crate) async fn hand_over(&self, room_id: &str, successor: &Successor) -> Result<(), SdkError> {
        self.set_admin(room_id, &successor.device_id, true).await?;
        let key = new_admin_key()?;
        let _: serde_json::Value = self.admin_request(room_id, AdminAction::AddAdminKey { admin: key.public() }).await?;
        let inherited = self.inner.lock().await.room(room_id)?.request_pairs();
        let handed = HandedKey { inherited, ..key.into() };
        let sealed = handover::seal(&successor.invite_key, room_id, &successor.device_id, &handed)
            .map_err(|error| SdkError::State(format!("crypto: {error}")))?;
        self.send_envelope(room_id, &Envelope::AdminHandover(sealed)).await.map(|_| ())
    }
}

/// Adopts the admin key a room admin handed to this device, unless it holds one the relay knows,
/// and announces it so the members know whose key it is.
pub fn on_handover(inner: &mut Inner, room_id: &str, sender: &str, handover: AdminHandover) -> Outcome {
    let me = inner.state.identity.device_id.clone();
    let Some(invite_private) = inner.state.person.as_ref().map(|person| person.invite.private.clone()) else { return Outcome::default() };
    let Some(room) = inner.state.rooms.get_mut(room_id) else { return Outcome::default() };
    let wanted = handover.device_id == me && sender != me && room.admin && room.is_admin(sender);
    if !wanted || (room.admin_key.is_some() && !room.admin_key_unregistered) {
        return Outcome::default();
    }
    let handed = match handover::open(&invite_private, room_id, &handover) {
        Ok(handed) => handed,
        Err(error) => return Outcome::error(format!("room {room_id}: the admin key handed over does not open, {error}")),
    };
    room.inherited_request_keys.extend(handed.inherited.iter().cloned());
    let key: OwnAdminKey = handed.into();
    room.admin_keys.insert(me, key.public());
    room.admin_key = Some(key);
    room.admin_key_unregistered = false;
    Outcome { events: Vec::new(), actions: vec![Action::AnnounceAdminKeys { room_id: room_id.into() }] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handed_key_replaces_only_a_key_the_relay_does_not_know() {
        let mut bob = crate::commits::tests::device("bob");
        bob.ensure_person().unwrap();
        let invite_key = bob.state.person.as_ref().unwrap().invite.public.clone();
        let mut room = crate::room_state::tests::room();
        (room.admin, room.admins) = (true, vec!["ada".into(), "bob".into()]);
        room.admin_key = Some(new_admin_key().unwrap());
        room.admin_key_unregistered = true;
        bob.state.rooms.insert(room.room_id.clone(), room);
        let handed = new_admin_key().unwrap();
        let sealed = handover::seal(&invite_key, "r", "bob", &handed.clone().into()).unwrap();

        assert!(on_handover(&mut bob, "r", "eve", sealed.clone()).actions.is_empty(), "only from an admin");
        let adopted = on_handover(&mut bob, "r", "ada", sealed.clone());
        assert_eq!(adopted.actions, vec![Action::AnnounceAdminKeys { room_id: "r".into() }]);
        let room = &bob.state.rooms["r"];
        assert_eq!((room.admin_key.as_ref(), room.admin_key_unregistered), (Some(&handed), false));
        let again = handover::seal(&invite_key, "r", "bob", &new_admin_key().unwrap().into()).unwrap();
        assert!(on_handover(&mut bob, "r", "ada", again).actions.is_empty(), "a key the relay knows stays");
    }
}
