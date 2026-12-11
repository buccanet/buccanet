//! Deleting this device, as app stores require of an account. The device leaves each of its rooms
//! as `leave_room` does, handing the admin role on where it is the only admin (`handover.rs`). A
//! person with other devices keeps them: this device signs itself out of the roster and hands the
//! new roster to them. The last device of a person takes back the friend names it left and
//! deletes the person's mailbox. The relay then deletes what it holds under the device, and this
//! device's state is cleared: nothing is saved after, and the host deletes the blob it kept.

use buccanet_protocol::api::{DeviceKind, codes, features};
use buccanet_protocol::devices::DevicesMessage;
use buccanet_protocol::mailbox::WatchMailbox;
use buccanet_protocol::person::verify_chain;

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::MemberInfo;
use crate::handover::Successor;
use crate::state::Persisted;

/// The member that takes the admin role from a device that leaves, among `candidates`: a device
/// of the same person first, then a person's device, then an agent, in the order the room lists them.
fn successor<'a>(candidates: impl Iterator<Item = &'a MemberInfo>, own_person: Option<&str>) -> Option<&'a MemberInfo> {
    let kin = |member: &MemberInfo| own_person.is_some() && member.person_id.as_deref() == own_person;
    candidates.min_by_key(|member| (!kin(member), member.kind != DeviceKind::Human))
}

/// How this device leaves a room.
#[derive(Debug, PartialEq)]
enum Departure {
    /// It is the room's only member: it forgets the room.
    Alone,
    /// It leaves, after handing the admin role to this member when it is the only admin. A room
    /// whose other members' persons this device never met keeps no admin.
    Leave { successor: Option<Successor> },
}

impl Inner {
    fn departure(&self, room_id: &str) -> Result<Departure, SdkError> {
        let room = self.room(room_id)?;
        let me = self.state.identity.device_id.as_str();
        if room.members.iter().all(|member| member.device_id == me) {
            return Ok(Departure::Alone);
        }
        if !(room.admin && room.admins.len() == 1) {
            return Ok(Departure::Leave { successor: None });
        }
        // Only a member whose person's invite key this device holds can open the key handed over.
        let reachable: Vec<(&MemberInfo, Vec<u8>)> = room
            .members
            .iter()
            .filter(|member| member.device_id != me)
            .filter_map(|member| Some((member, self.invite_key_of(member)?)))
            .collect();
        let own_person = self.own_person_id();
        let chosen = successor(reachable.iter().map(|(member, _)| *member), own_person.as_deref());
        let successor = chosen.and_then(|chosen| reachable.iter().find(|(member, _)| member.device_id == chosen.device_id));
        Ok(Departure::Leave {
            successor: successor
                .map(|(member, invite_key)| Successor { device_id: member.device_id.clone(), invite_key: invite_key.clone() }),
        })
    }

    /// The person's devices other than this one.
    fn other_devices(&self) -> Vec<String> {
        let me = &self.state.identity.device_id;
        let roster = self.state.person.as_ref().and_then(|person| verify_chain(&person.chain).ok());
        roster.map(|roster| roster.devices.into_iter().map(|device| device.device_id).filter(|id| id != me).collect()).unwrap_or_default()
    }

    /// The rooms to leave before the devices room, which goes last.
    fn rooms_but(&self, devices_room: Option<&str>) -> Vec<String> {
        self.state.rooms.keys().filter(|room_id| Some(room_id.as_str()) != devices_room).cloned().collect()
    }
}

impl Client {
    /// Deletes this device: it leaves every room, leaves its person's roster when the person has
    /// other devices or else deletes the person's mailbox and friend names, and asks the relay to
    /// delete everything it holds under the device. Once it returns, the relay refuses the
    /// device's token, and the host deletes the state blob it kept. A call that failed half way
    /// can be made again: each step skips what an earlier call did.
    pub async fn delete_this_device(&self) -> Result<(), SdkError> {
        if !self.relay.info().await?.features.iter().any(|feature| feature == features::DELETION) {
            return Err(SdkError::Invalid("this relay cannot delete a device yet: its operator has to update it".into()));
        }
        self.ready().await?;
        self.clear_push_token().await?;
        let (devices_room, rooms, others) = {
            let inner = self.inner.lock().await;
            let devices_room = inner.devices_room();
            (devices_room.clone(), inner.rooms_but(devices_room.as_deref()), inner.other_devices())
        };
        for room_id in rooms {
            self.depart(&room_id).await?;
        }
        match (others.is_empty(), devices_room) {
            (true, devices_room) => {
                if let Some(room_id) = devices_room {
                    self.depart(&room_id).await?;
                }
                self.close_person().await?;
            }
            (false, Some(room_id)) => {
                self.leave_roster(&room_id).await?;
                self.depart(&room_id).await?;
            }
            (false, None) => return Err(SdkError::State("the person's other devices share no devices room with this one".into())),
        }
        self.relay.delete_device().await?;
        self.wipe().await;
        Ok(())
    }

    async fn depart(&self, room_id: &str) -> Result<(), SdkError> {
        let departure = self.inner.lock().await.departure(room_id)?;
        match departure {
            Departure::Alone => self.forget_room(room_id).await,
            Departure::Leave { successor } => {
                if let Some(successor) = successor {
                    self.hand_over(room_id, &successor).await?;
                }
                self.announce_leaving(room_id).await
            }
        }
    }

    /// Signs this device out of the person's roster and hands the new roster to the other devices,
    /// which announce the person's card without it.
    async fn leave_roster(&self, devices_room: &str) -> Result<(), SdkError> {
        let secrets = {
            let mut inner = self.inner.lock().await;
            let me = inner.state.identity.device_id.clone();
            let roster = inner.state.person.as_ref().and_then(|person| verify_chain(&person.chain).ok());
            if roster.is_some_and(|roster| roster.device(&me).is_some()) {
                inner.append_removal(&me)?;
                self.persist(&inner);
            }
            inner.secrets().ok_or_else(|| SdkError::State("no person".into()))?
        };
        self.send_devices(devices_room, DevicesMessage::Secrets(Box::new(secrets))).await
    }

    /// The last device of a person takes back its friend names and deletes its mailbox.
    async fn close_person(&self) -> Result<(), SdkError> {
        self.take_back_handles().await?;
        let Some(watch) = self.inner.lock().await.mailbox_watch() else { return Ok(()) };
        match self.relay.delete_mailbox(&WatchMailbox { mailbox_id: watch.mailbox_id, secret: watch.secret }).await {
            Err(error) if error.relay_code() != Some(codes::NOT_FOUND) => Err(error),
            _ => {
                let mut inner = self.inner.lock().await;
                if let Some(person) = inner.state.person.as_mut() {
                    person.mailbox = None;
                }
                self.persist(&inner);
                Ok(())
            }
        }
    }

    /// Clears what this device holds, its keys included, and saves nothing from now on.
    async fn wipe(&self) {
        let mut inner = self.inner.lock().await;
        let groups: Vec<Vec<u8>> = inner.state.rooms.values().map(|room| room.group_id.clone()).collect();
        for group_id in groups {
            let _ = inner.mls.delete_group(&group_id);
        }
        inner.deleted = true;
        inner.state = Persisted::new(inner.state.identity.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(device_id: &str, kind: DeviceKind, person_id: Option<&str>) -> MemberInfo {
        MemberInfo {
            device_id: device_id.into(),
            name: device_id.into(),
            kind,
            admin: false,
            person_id: person_id.map(str::to_string),
            photo: None,
            silenced: false,
            own: false,
            verified: false,
            invitable: false,
        }
    }

    #[test]
    fn the_admin_role_goes_to_a_device_of_the_same_person_then_to_a_person() {
        let members = [
            member("bot", DeviceKind::Agent, Some("q")),
            member("bob", DeviceKind::Human, Some("r")),
            member("phone", DeviceKind::Human, Some("p")),
        ];
        let pick = |count: usize, own: Option<&str>| successor(members[..count].iter(), own).map(|member| member.device_id.as_str());
        assert_eq!(pick(3, Some("p")), Some("phone"));
        assert_eq!(pick(2, Some("p")), Some("bob"));
        assert_eq!(pick(1, Some("p")), Some("bot"));
        assert_eq!(pick(0, Some("p")), None);
        assert_eq!(pick(3, None), Some("bob"), "no person known makes nobody kin");
    }

    #[test]
    fn a_device_alone_in_a_room_forgets_it_and_a_sole_admin_hands_the_role_on() {
        let mut inner = crate::commits::tests::device("me");
        inner.ensure_person().unwrap();
        let own = inner.own_person_id();
        let mut room = crate::room_state::tests::room();
        room.members = vec![member("me", DeviceKind::Human, own.as_deref())];
        (room.admin, room.admins) = (true, vec!["me".into()]);
        inner.state.rooms.insert(room.room_id.clone(), room.clone());
        assert_eq!(inner.departure("r").unwrap(), Departure::Alone);

        room.members.push(member("stranger", DeviceKind::Human, None));
        inner.state.rooms.insert(room.room_id.clone(), room.clone());
        assert_eq!(inner.departure("r").unwrap(), Departure::Leave { successor: None }, "nobody can open a handover");

        room.members.push(member("phone", DeviceKind::Human, own.as_deref()));
        inner.state.rooms.insert(room.room_id.clone(), room.clone());
        let invite_key = inner.state.person.as_ref().unwrap().invite.public.clone();
        assert_eq!(
            inner.departure("r").unwrap(),
            Departure::Leave { successor: Some(Successor { device_id: "phone".into(), invite_key }) }
        );

        room.admins.push("stranger".into());
        inner.state.rooms.insert(room.room_id.clone(), room);
        assert_eq!(inner.departure("r").unwrap(), Departure::Leave { successor: None }, "another admin stays");
    }
}
