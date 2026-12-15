//! Leaving a room: the CLI's `bucca leave` and the `leave_room` tool. The only admin of a group
//! names a successor, who takes the role and an admin key the relay knows before this device
//! goes; without one the core refuses with `last_admin`, and the refusal says who can take over,
//! the profile's owner first.
//!
//! Making someone admin grants power, so an agent names freely only a device of its owner's
//! person, which gives the owner the room back. Naming anyone else takes the setting the owner
//! uses for an agent's other admin acts, `allowAgentApprovals`. A person's profile is not gated.

use buccanet_agent::text;
use buccanet_sdk::{Client, DeviceKind, LAST_ADMIN_CODE, MemberInfo};

use super::admin_tools::member_device;
use crate::profile::ProfileConfig;

/// Who leaves: the client of the profile, and its settings.
pub struct Leaver<'a> {
    pub client: &'a Client,
    pub config: &'a ProfileConfig,
}

/// Whose devices count as the owner's: the owner's device, and its person once its card is known.
struct Owner<'a> {
    device: Option<&'a str>,
    person: Option<String>,
}

impl Owner<'_> {
    fn holds(&self, member: &MemberInfo) -> bool {
        self.device == Some(member.device_id.as_str()) || (self.person.is_some() && member.person_id == self.person)
    }
}

/// True when the profile may make `successor` admin: a person's profile, an agent its owner let
/// act as admin, or any agent handing the room to its owner.
fn may_hand_to(config: &ProfileConfig, owner: &Owner, successor: &MemberInfo) -> bool {
    config.kind == DeviceKind::Human || config.allow_agent_approvals || owner.holds(successor)
}

impl Leaver<'_> {
    /// Leaves `room`, handing the admin role to the member `successor` names first when there is one.
    pub async fn leave(&self, room: &str, successor: Option<&str>) -> Result<(), String> {
        let left = match successor {
            Some(wanted) => {
                let device = self.successor(room, wanted).await?;
                self.client.leave_room_handing_over(room, &device).await
            }
            None => self.client.leave_room(room).await,
        };
        match left {
            Ok(()) => Ok(()),
            Err(error) if error.code() == Some(LAST_ADMIN_CODE) => Err(self.last_admin(room).await),
            Err(error) => Err(error.to_string()),
        }
    }

    /// The device of the member `wanted` names, when this profile may make it admin.
    async fn successor(&self, room: &str, wanted: &str) -> Result<String, String> {
        let others = self.others(room).await?;
        let device = member_device(&others, wanted)?;
        let owner = self.owner().await;
        let chosen =
            others.iter().find(|member| member.device_id == device).ok_or_else(|| format!("No member of this room matches {wanted}."))?;
        if may_hand_to(self.config, &owner, chosen) {
            return Ok(device);
        }
        Err(format!(
            "Making {} admin needs your owner's permission for an agent's admin acts: they set allowAgentApprovals to true in this \
             profile's profile.json. Or name your owner, who gets the room back. {}",
            text::line(&chosen.name),
            successors(&others, &owner)
        ))
    }

    /// The members of `room` other than this person's devices.
    async fn others(&self, room: &str) -> Result<Vec<MemberInfo>, String> {
        let members = self.client.room(room).await.map_err(|error| error.to_string())?.members;
        Ok(members.into_iter().filter(|member| !member.own).collect())
    }

    /// The owner's device, and its person as a member of any room of this profile shows it.
    async fn owner(&self) -> Owner<'_> {
        let device = self.config.owner_device_id.as_deref();
        let rooms = match device {
            Some(_) => self.client.rooms().await,
            None => Vec::new(),
        };
        let members = rooms.into_iter().flat_map(|room| room.members);
        let person = members.filter(|member| Some(member.device_id.as_str()) == device).find_map(|member| member.person_id);
        Owner { device, person }
    }

    /// Why the only admin cannot just leave, and the members who can take over.
    async fn last_admin(&self, room: &str) -> String {
        let others = self.others(room).await.unwrap_or_default();
        format!(
            "You are the only admin of this room, so someone takes over before you leave. Name them with \
             `--successor <name or device id>` (the `successor` argument of leave_room). {}",
            successors(&others, &self.owner().await)
        )
    }
}

/// The members who can take the admin role, another person's device whose card this device
/// holds, the owner's first.
fn successors(others: &[MemberInfo], owner: &Owner) -> String {
    let mut able: Vec<&MemberInfo> = others.iter().filter(|member| member.person_id.is_some() || owner.holds(member)).collect();
    able.sort_by_key(|member| !owner.holds(member));
    if able.is_empty() {
        return "No member can take over yet: invite someone, or wait until a member's card arrives.".into();
    }
    let named = able.iter().map(|member| {
        let yours = if owner.holds(member) { ", your owner" } else { "" };
        format!("{} (device {}{yours})", text::line(&member.name), member.device_id)
    });
    format!("Who can take over: {}.", named.collect::<Vec<_>>().join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(device_id: &str, name: &str, person: Option<&str>) -> MemberInfo {
        MemberInfo { name: name.into(), person_id: person.map(str::to_string), ..MemberInfo::unverified(device_id) }
    }

    fn config(kind: DeviceKind, allowed: bool) -> ProfileConfig {
        ProfileConfig {
            device_id: "agent".into(),
            name: "Agent".into(),
            kind,
            relay_url: "http://relay".into(),
            owner_device_id: Some("ilan-laptop".into()),
            allow_agent_approvals: allowed,
        }
    }

    #[test]
    fn an_agent_hands_the_room_to_its_owner_freely_and_to_others_with_permission() {
        let owner = Owner { device: Some("ilan-laptop"), person: Some("ilan".into()) };
        let (laptop, phone, bob) = (
            member("ilan-laptop", "Ilan", Some("ilan")),
            member("ilan-phone", "Ilan phone", Some("ilan")),
            member("b0b", "Bob", Some("bob")),
        );
        assert!(may_hand_to(&config(DeviceKind::Agent, false), &owner, &laptop));
        assert!(may_hand_to(&config(DeviceKind::Agent, false), &owner, &phone), "another device of the owner's person");
        assert!(!may_hand_to(&config(DeviceKind::Agent, false), &owner, &bob));
        assert!(may_hand_to(&config(DeviceKind::Agent, true), &owner, &bob));
        assert!(may_hand_to(&config(DeviceKind::Human, false), &owner, &bob), "a person's profile is not gated");
        let listed = successors(&[bob, member("x1", "Ghost", None), laptop], &owner);
        assert_eq!(listed, "Who can take over: Ilan (device ilan-laptop, your owner), Bob (device b0b).");
        assert!(successors(&[], &owner).starts_with("No member can take over yet"));
    }
}
