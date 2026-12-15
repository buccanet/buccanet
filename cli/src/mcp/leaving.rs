//! Leaving a room: the CLI's `bucca leave` and the `leave_room` tool. The only admin of a group
//! names a successor, who takes the role and an admin key the relay knows before this device
//! goes; without one the core refuses with `last_admin`, and the refusal says who can take over.

use buccanet_agent::text;
use buccanet_sdk::{Client, LAST_ADMIN_CODE, MemberInfo};

use super::admin_tools::member_device;

/// Leaves `room`, handing the admin role to the member `successor` names first when there is one.
pub async fn leave(client: &Client, room: &str, successor: Option<&str>) -> Result<(), String> {
    let left = match successor {
        Some(wanted) => {
            let members = client.room(room).await.map_err(|error| error.to_string())?.members;
            let others: Vec<MemberInfo> = members.into_iter().filter(|member| !member.own).collect();
            let device = member_device(&others, wanted)?;
            client.leave_room_handing_over(room, &device).await
        }
        None => client.leave_room(room).await,
    };
    match left {
        Ok(()) => Ok(()),
        Err(error) if error.code() == Some(LAST_ADMIN_CODE) => Err(last_admin(client, room).await),
        Err(error) => Err(error.to_string()),
    }
}

/// Why the only admin cannot just leave, and the members who can take over.
async fn last_admin(client: &Client, room: &str) -> String {
    let members = client.room(room).await.map(|info| info.members).unwrap_or_default();
    format!(
        "You are the only admin of this room, so someone takes over before you leave. Name them with \
         `--successor <name or device id>` (the `successor` argument of leave_room). {}",
        successors(&members)
    )
}

/// The members who can take the admin role: another person's device whose card this device holds.
fn successors(members: &[MemberInfo]) -> String {
    let able: Vec<String> = members
        .iter()
        .filter(|member| !member.own && member.person_id.is_some())
        .map(|member| format!("{} (device {})", text::line(&member.name), member.device_id))
        .collect();
    if able.is_empty() {
        return "No member can take over yet: invite someone, or wait until a member's card arrives.".into();
    }
    format!("Who can take over: {}.", able.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(device_id: &str, name: &str, own: bool, person: bool) -> MemberInfo {
        MemberInfo { name: name.into(), own, person_id: person.then(|| format!("p-{device_id}")), ..MemberInfo::unverified(device_id) }
    }

    #[test]
    fn the_refusal_lists_the_other_persons_who_can_take_over() {
        let members = [member("me", "Ada", true, true), member("b0b", "Bob", false, true), member("x1", "Ghost", false, false)];
        assert_eq!(successors(&members), "Who can take over: Bob (device b0b).");
        assert!(successors(&members[..1]).starts_with("No member can take over yet"));
    }
}
