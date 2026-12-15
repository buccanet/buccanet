//! Direct chats and invitations between persons. Opening a direct chat makes a room of the
//! `direct` kind and leaves its invitation in the other person's sealed mailbox; inviting contacts
//! into a room does the same for a group. An invitation from a contact is taken at once; one from
//! anyone else waits until the person accepts or declines it.

use buccanet_protocol::api::{DeviceKind, RoomPolicy, codes};
use buccanet_protocol::kind::RoomKind;
use buccanet_protocol::letter::{Letter, LetterBody};
use buccanet_protocol::person::{PersonCard, verify_chain};
use serde::{Deserialize, Serialize};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::{ClientEvent, RoomInfo};

/// An invitation waiting for the person's answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Invitation {
    pub letter_id: String,
    pub person_id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub room_id: String,
    pub direct: bool,
    pub title: Option<String>,
}

/// An invitation as the device keeps it, with the invite it joins by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldInvitation {
    #[serde(flatten)]
    pub invitation: Invitation,
    pub invite: String,
}

/// What becomes of an invitation that arrived.
enum Fate {
    Drop,
    /// Join at once, with the room's name the invitation gave.
    Take(String, Option<String>),
    Hold(Box<HeldInvitation>),
}

impl Inner {
    /// The direct chat this device has with a person.
    pub(crate) fn direct_room_with(&self, person_id: &str) -> Option<String> {
        let open = |room: &&crate::room_state::RoomState| room.peer.as_deref() == Some(person_id) && !room.peer_left;
        self.state.rooms.values().find(open).map(|room| room.room_id.clone())
    }

    fn fate(&mut self, letter_id: &str, letter: &Letter) -> Fate {
        let LetterBody::Invitation { room_id, invite, direct, title } = &letter.body else { return Fate::Drop };
        let person_id = letter.from.about.person_id.clone();
        self.adopt_card(letter.from.clone());
        let blocked = self.state.contacts.blocks(&person_id);
        let known = self.state.rooms.contains_key(room_id) || self.state.requests.iter().any(|request| &request.room_id == room_id);
        // Two persons who opened a chat to each other at once keep the room with the smaller id.
        let superseded = *direct && self.direct_room_with(&person_id).is_some_and(|existing| room_id.as_str() >= existing.as_str());
        if blocked || known || superseded {
            return Fate::Drop;
        }
        if self.state.contacts.holds(&person_id) {
            return Fate::Take(invite.clone(), title.clone());
        }
        if self.state.invitations.iter().any(|held| held.invitation.letter_id == letter_id) {
            return Fate::Drop;
        }
        let about = &letter.from.about;
        let invitation = Invitation {
            letter_id: letter_id.to_string(),
            person_id,
            name: about.name.clone(),
            kind: about.kind,
            room_id: room_id.clone(),
            direct: *direct,
            title: title.clone(),
        };
        Fate::Hold(Box::new(HeldInvitation { invitation, invite: invite.clone() }))
    }

    /// True when a device belongs to one of the two persons of a direct chat, as their rosters say:
    /// a device a person linked later joins its direct chats.
    pub(crate) fn on_direct_roster(&self, room_id: &str, device_id: &str, public_key: &[u8]) -> bool {
        let Some(RoomKind::Direct { persons }) = self.state.rooms.get(room_id).and_then(|room| room.kind.clone()) else { return false };
        let own = self
            .state
            .person
            .as_ref()
            .filter(|_| self.own_person_id().is_some_and(|id| persons.contains(&id)))
            .map(|person| person.chain.clone());
        let others = persons.iter().filter_map(|person| self.state.cards.get(person).map(|card| card.chain.clone()));
        own.into_iter()
            .chain(others)
            .filter_map(|chain| verify_chain(&chain).ok())
            .any(|roster| roster.device(device_id).is_some_and(|device| device.public_key == public_key))
    }

    /// Lets a person's devices in on their own once they ask.
    pub(crate) fn expect_person(&mut self, room_id: &str, card: &PersonCard) -> Result<(), SdkError> {
        let roster = verify_chain(&card.chain).map_err(|error| SdkError::Invalid(error.to_string()))?;
        let room = self.room_mut(room_id)?;
        for device in roster.devices {
            if !room.expected.iter().any(|known| known.device_id == device.device_id) {
                room.expected.push(device);
            }
        }
        Ok(())
    }
}

impl Client {
    /// Takes an invitation: a contact's is joined at once, anyone else's waits for an answer.
    pub(crate) async fn on_invitation(&self, letter_id: &str, letter: Letter) {
        let fate = {
            let mut inner = self.inner.lock().await;
            let fate = inner.fate(letter_id, &letter);
            if let Fate::Hold(held) = &fate {
                inner.state.invitations.push((**held).clone());
            }
            self.persist(&inner);
            fate
        };
        match fate {
            Fate::Drop => self.delete_letter(letter_id).await,
            Fate::Take(invite, title) => {
                if let Err(error) = self.join_invited(&invite, title).await {
                    self.host.on_event(ClientEvent::Error { message: format!("invitation: {error}") });
                }
                self.delete_letter(letter_id).await;
            }
            Fate::Hold(held) => self.host.on_event(ClientEvent::Invited { invitation: held.invitation }),
        }
    }

    /// The direct chat with a person: the one this device has, or a new one whose invitation
    /// waits in the person's mailbox.
    pub async fn open_direct(&self, person_id: &str) -> Result<RoomInfo, SdkError> {
        let (existing, card, own) = {
            let inner = self.inner.lock().await;
            let own = inner.own_person_id().ok_or_else(|| SdkError::State("this device has no person yet".into()))?;
            (inner.direct_room_with(person_id), inner.card_for(person_id)?, own)
        };
        if let Some(room_id) = existing {
            return self.room(&room_id).await;
        }
        let kind = RoomKind::Direct { persons: [own, person_id.to_string()] };
        let room = self.create_room_as(None, RoomPolicy::default(), Some(kind)).await?;
        self.inner.lock().await.expect_person(&room.room_id, &card)?;
        let invite = self.create_invite(&room.room_id).await?;
        self.send_letter(&card, LetterBody::Invitation { room_id: room.room_id.clone(), invite, direct: true, title: None }).await?;
        self.room(&room.room_id).await
    }

    /// Invites contacts into a room: each gets the room's invitation in its mailbox.
    pub async fn invite_contacts(&self, room_id: &str, persons: &[String]) -> Result<(), SdkError> {
        let (cards, title) = {
            let mut inner = self.inner.lock().await;
            let cards = persons.iter().map(|person| inner.invitable_card(person)).collect::<Result<Vec<_>, _>>()?;
            for card in &cards {
                inner.expect_person(room_id, card)?;
            }
            self.persist(&inner);
            (cards, inner.room(room_id)?.title.clone())
        };
        let invite = self.create_invite(room_id).await?;
        for card in &cards {
            let body = LetterBody::Invitation { room_id: room_id.to_string(), invite: invite.clone(), direct: false, title: title.clone() };
            self.send_letter(card, body).await?;
        }
        Ok(())
    }

    pub async fn invitations(&self) -> Vec<Invitation> {
        self.inner.lock().await.state.invitations.iter().map(|held| held.invitation.clone()).collect()
    }

    /// Accepts an invitation: asks to join its room, which the inviter's device lets in.
    /// Asks to join the room of an invitation. An invitation whose room was given up, its link
    /// revoked or expired, fails with that code and leaves the mailbox, since it can never open.
    pub async fn accept_invitation(&self, letter_id: &str) -> Result<(), SdkError> {
        let held = self.take_invitation(letter_id).await?;
        let joined = self.join_invited(&held.invite, held.invitation.title.clone()).await;
        let dead = joined
            .as_ref()
            .err()
            .and_then(SdkError::relay_code)
            .is_some_and(|code| [codes::INVITE_EXPIRED, codes::NOT_FOUND].contains(&code));
        if joined.is_ok() || dead {
            self.answered(letter_id).await;
        } else {
            self.keep_invitation(held).await;
        }
        joined.map(|_| ())
    }

    /// Puts back an invitation whose join failed for a reason that may pass, such as the
    /// network, so the person can accept it again.
    async fn keep_invitation(&self, held: HeldInvitation) {
        let mut inner = self.inner.lock().await;
        inner.state.invitations.push(held);
        self.persist(&inner);
    }

    pub async fn decline_invitation(&self, letter_id: &str) -> Result<(), SdkError> {
        self.take_invitation(letter_id).await?;
        self.answered(letter_id).await;
        Ok(())
    }

    /// Empties the letter, and tells the person's other devices, which hold the same invitation.
    async fn answered(&self, letter_id: &str) {
        self.delete_letter(letter_id).await;
        self.tell_devices(buccanet_protocol::devices::DevicesMessage::Answered { letter_id: letter_id.to_string() }).await;
    }

    async fn take_invitation(&self, letter_id: &str) -> Result<HeldInvitation, SdkError> {
        let mut inner = self.inner.lock().await;
        let index = inner.state.invitations.iter().position(|held| held.invitation.letter_id == letter_id);
        let held =
            index.map(|index| inner.state.invitations.remove(index)).ok_or_else(|| SdkError::Invalid("no such invitation".into()))?;
        self.persist(&inner);
        Ok(held)
    }

    /// Deletes a direct chat from this device. With the other person gone, or not joined yet,
    /// there is nobody to tell: the room's links are revoked, so an invitation still waiting in
    /// their mailbox no longer opens it, and the room is forgotten. Otherwise, when this device
    /// holds the admin role alone, it hands the role over with an admin key the relay knows, so the
    /// other person acts as admin once this device is gone.
    pub(crate) async fn leave_direct(&self, room_id: &str) -> Result<(), SdkError> {
        let (peer_device, sole_admin) = {
            let inner = self.inner.lock().await;
            let room = inner.room(room_id)?;
            let own = inner.own_devices();
            let peer = room.members.iter().find(|member| !own.contains(&member.device_id)).map(|member| member.device_id.clone());
            (peer, room.admin && room.admins.len() == 1)
        };
        let Some(peer_device) = peer_device else {
            self.revoke_all_invites(room_id).await;
            return self.forget_room(room_id).await;
        };
        if sole_admin {
            return self.leave_room_handing_over(room_id, &peer_device).await;
        }
        self.announce_leaving(room_id).await
    }
}
