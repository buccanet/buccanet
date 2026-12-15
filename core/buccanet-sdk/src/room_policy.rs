//! A room's policy after its creation: an admin turns approval of new members on or off and
//! changes the member cap or the agent burst, as WhatsApp's "Approve new participants" does.
//! The group carries the policy, which members read (`room_details.rs`); the relay keeps a copy
//! for what it decides alone, which an admin's client sends once the group carries a new policy,
//! and again whenever it finds the relay's copy behind the group's. The admin device that turns
//! approval off lets in the requests waiting then: its person just said anyone with a link may
//! join (PROTOCOL.md, "Changing the policy").

use buccanet_protocol::api::{AdminAction, RoomPolicy};

use crate::client::Client;
use crate::error::SdkError;
use crate::room_details::SettingsEdit;
use crate::room_state::RoomState;

impl RoomState {
    /// Why an admin's edit cannot apply to this room's policy: out of the bounds a relay takes,
    /// or a member cap below the members it holds now.
    pub fn check_policy_edit(&self, edit: &SettingsEdit) -> Result<(), SdkError> {
        let policy = self.settings_to_commit(*edit).policy;
        policy.check().map_err(SdkError::Invalid)?;
        if (policy.max_members as usize) < self.members.len() {
            return Err(SdkError::Invalid(format!("this room holds {} members already", self.members.len())));
        }
        Ok(())
    }
}

impl Client {
    /// After a settings commit: the relay takes the group's policy when it changed, and turning
    /// approval off lets in the requests waiting. The group carries the change already, so a
    /// relay that cannot take it yet, such as one from before `setPolicy`, fails nothing: the
    /// admin's next refresh of the room sends it again.
    pub(crate) async fn follow_policy(&self, room_id: &str, before: RoomPolicy) -> Result<(), SdkError> {
        let now = self.inner.lock().await.room(room_id)?.policy;
        if now == before {
            return Ok(());
        }
        if let Err(error) = self.share_policy(room_id, now).await {
            tracing::warn!("policy of room {room_id}: {error}");
        }
        if before.approval && !now.approval {
            self.admit_waiting(room_id).await;
        }
        Ok(())
    }

    /// Gives the relay the policy the group carries.
    pub(crate) async fn share_policy(&self, room_id: &str, policy: RoomPolicy) -> Result<(), SdkError> {
        let _: serde_json::Value = self.admin_request(room_id, AdminAction::SetPolicy { policy }).await?;
        Ok(())
    }

    /// Lets in every request waiting: the ones not opened yet, which a room without approval
    /// lets in as it opens them, then the ones this device opened earlier.
    async fn admit_waiting(&self, room_id: &str) {
        if let Err(error) = self.open_requests(room_id).await {
            tracing::warn!("requests of room {room_id}: {error}");
        }
        let opened: Vec<String> = match self.inner.lock().await.room(room_id) {
            Ok(room) => room.opened.iter().map(|opened| opened.request_id.clone()).collect(),
            Err(_) => return,
        };
        for request_id in opened {
            if let Err(error) = self.approve(room_id, &request_id).await {
                tracing::warn!("request {request_id} of room {room_id}: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::NO_AGENT_BURST;

    use super::*;
    use crate::events::MemberInfo;
    use crate::room_state::tests::room;
    use crate::system::SystemEvent;

    #[test]
    fn an_edit_stays_within_the_bounds_and_above_the_members_held() {
        let mut held = RoomState { members: (0..5).map(|n| MemberInfo::unverified(&format!("d{n}"))).collect(), ..room() };
        let edit = |max_members, agent_burst| SettingsEdit { max_members, agent_burst, ..SettingsEdit::default() };
        assert!(held.check_policy_edit(&edit(Some(5), None)).is_ok());
        assert!(held.check_policy_edit(&edit(Some(4), None)).is_err(), "fewer seats than members");
        assert!(held.check_policy_edit(&edit(Some(1001), None)).is_err());
        assert!(held.check_policy_edit(&edit(None, Some(0))).is_err());
        assert!(held.check_policy_edit(&edit(None, Some(NO_AGENT_BURST))).is_ok());
        let off = held.settings_to_commit(SettingsEdit { approval: Some(false), ..SettingsEdit::default() });
        assert!(!off.policy.approval && off.policy.max_members == held.policy.max_members);
        let lines = held.adopt_settings(off);
        assert_eq!(lines, [SystemEvent::Approval { on: false }], "members see approval turned off");
        let wider = held.settings_to_commit(edit(Some(100), Some(5)));
        assert_eq!(held.adopt_settings(wider), [SystemEvent::MemberLimit { max: 100 }, SystemEvent::AgentBurst { burst: 5 }]);
    }
}
