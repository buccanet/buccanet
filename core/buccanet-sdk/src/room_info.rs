//! A room as apps see it: its members, its place in the list, what waits in it and what the
//! person's settings say of it.

use buccanet_protocol::kind::RoomKind;

use crate::events::{MemberInfo, RoomInfo};
use crate::room_state::RoomState;

impl RoomState {
    pub fn info(&self) -> RoomInfo {
        let last_activity_ms = self.last_activity_ms();
        RoomInfo {
            room_id: self.room_id.clone(),
            title: self.title.clone(),
            policy: self.policy,
            members: self.members.iter().map(|member| self.marked(member)).collect(),
            admin: self.admin,
            last_seq: self.last_seq,
            rules: self.rules.clone(),
            listed: self.listed,
            read_seq: self.read_seq,
            peer: self.peer.clone(),
            devices: matches!(self.kind, Some(RoomKind::Devices { .. })),
            unread: self.visible().filter(|message| message.seq > self.read_seq && !message.own && message.system.is_none()).count() as u32,
            notifications: self.notifications,
            last_activity_ms,
            last_message: self.last_message(),
            draft: self.draft.clone(),
            pinned: self.pinned(),
            pinned_at_ms: self.prefs.pinned_at,
            archived: self.prefs.archived(last_activity_ms),
            marked_unread: self.prefs.marked_unread,
            locked: self.prefs.locked,
            lists: self.prefs.lists.clone(),
            description: self.details.description.clone(),
            photo: (!self.details.photo.is_empty()).then(|| buccanet_protocol::photo::content_id(&self.details.photo)),
            admins_only: self.details.admins_only,
            disappearing_secs: self.details.disappearing_secs,
            share_history: self.details.share_history,
            may_write: self.admin || !self.details.admins_only,
        }
    }

    /// What names a member among the silenced: its person, or its device when no card is known.
    pub fn silence_key(member: &MemberInfo) -> String {
        member.person_id.clone().unwrap_or_else(|| member.device_id.clone())
    }

    /// True when the person silenced this member here.
    pub fn is_silenced(&self, member: &MemberInfo) -> bool {
        self.silenced.contains(&Self::silence_key(member))
    }

    fn marked(&self, member: &MemberInfo) -> MemberInfo {
        MemberInfo { silenced: self.is_silenced(member), ..member.clone() }
    }
}
