//! A room as apps see it: its members, its place in the list, what waits in it and what the
//! person's settings say of it.

use buccanet_protocol::kind::RoomKind;

use crate::events::{ChatMessage, MemberInfo, RoomInfo};
use crate::room_state::RoomState;

impl RoomState {
    pub fn info(&self) -> RoomInfo {
        let last_activity_ms = self.last_activity_ms();
        let mentions = self.unread_mentions();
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
            peer_name: self.peer_name.clone(),
            devices: matches!(self.kind, Some(RoomKind::Devices { .. })),
            unread: self.visible().filter(|message| message.seq > self.read_seq && !message.own && message.system.is_none()).count() as u32,
            notifications: self.notifications,
            notifications_chosen: self.notifications_chosen,
            stranger: self.stranger,
            last_activity_ms,
            last_message: self.last_message(),
            draft: self.draft.clone(),
            draft_reply: self.draft_reply.clone().map(|quote| self.quote(quote)),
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
            unread_mentions: mentions.len() as u32,
            first_unread_mention: mentions.first().cloned(),
        }
    }

    /// The unread messages that name the person, name everyone or answer one of its messages,
    /// oldest first, by id.
    pub fn unread_mentions(&self) -> Vec<String> {
        let own: Vec<&str> = self.members.iter().filter(|member| member.own).map(|member| member.device_id.as_str()).collect();
        let answers_own = |message: &ChatMessage| {
            message.reply_to.as_ref().is_some_and(|quote| self.messages.iter().any(|held| held.id == quote.id && held.own))
        };
        self.visible()
            .filter(|message| message.seq > self.read_seq && !message.own)
            .filter(|message| message.mentions_all || message.mentions.iter().any(|id| own.contains(&id.as_str())) || answers_own(message))
            .map(|message| message.id.clone())
            .collect()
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
