//! This person's changes to messages on their way to the relay: shown at once on their message,
//! saved before they go, sent after the room's texts so a reaction to a text just written follows
//! it, and taken back with `ChangeRefused` when the relay refuses them.

use buccanet_protocol::api::Accepted;
use serde::{Deserialize, Serialize};

use crate::changes::{Change, allowed};
use crate::client::Client;
use crate::error::SdkError;
use crate::events::{ChatMessage, ClientEvent};
use crate::outbox::{new_message_id, passing, retry_delay};
use crate::time::now_ms;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutgoingChange {
    /// The id the relay deduplicates on.
    pub id: String,
    pub change: Change,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub retry_at_ms: u64,
}

/// True when a newer change replaces an older one waiting: a second reaction, edit or pin of
/// the same message.
fn replaces(newer: &Change, older: &Change) -> bool {
    newer.target() == older.target() && std::mem::discriminant(newer) == std::mem::discriminant(older)
}

impl Client {
    /// Checks a change against the room's rules, keeps it in the outbox and returns the message
    /// as it now shows. The open stream sends it.
    pub(crate) async fn queue_change(&self, room_id: &str, change: Change) -> Result<ChatMessage, SdkError> {
        let view = {
            let mut inner = self.inner.lock().await;
            let sender = inner.sender(&self.device_id());
            let room = inner.room(room_id)?;
            let target = room
                .messages
                .iter()
                .find(|message| message.id == change.target())
                .ok_or_else(|| SdkError::Invalid("this device does not hold that message".into()))?;
            let author_key = inner.sender(&target.sender_device_id).key;
            if !allowed(room, target, &sender, &author_key, &change) {
                return Err(SdkError::Invalid(format!("this {} is not possible on that message", change.name())));
            }
            let room = inner.room_mut(room_id)?;
            room.changes.retain(|waiting| !replaces(&change, &waiting.change));
            let target_id = change.target().to_string();
            room.changes.push(OutgoingChange { id: new_message_id(), change, attempts: 0, retry_at_ms: 0 });
            let view = room.messages.iter().find(|message| message.id == target_id).map(|message| room.view(message, room.reached()));
            self.persist(&inner);
            view.ok_or_else(|| SdkError::Invalid("the message is gone".into()))?
        };
        self.host.on_event(ClientEvent::MessageUpdated { message: view.clone() });
        self.live.lock().expect("the live state lock").poke_outbox();
        Ok(view)
    }

    /// Sends a room's due changes in order. False when a passing failure postponed the rest.
    pub(crate) async fn flush_changes(&self, room_id: &str) -> bool {
        while let Some(next) = self.due_change(room_id).await {
            match self.send_envelope_as(room_id, &next.change.envelope(), &next.id).await {
                Ok(accepted) => self.change_taken(room_id, &next, accepted).await,
                Err(error) if passing(&error) => {
                    self.postpone_change(room_id, &next.id).await;
                    return false;
                }
                Err(error) => self.change_refused(room_id, &next, &error).await,
            }
        }
        true
    }

    /// When the room's next postponed change may go.
    pub(crate) fn change_retry_ms(room: &crate::room_state::RoomState) -> Option<u64> {
        room.changes.first().map(|change| change.retry_at_ms)
    }

    async fn due_change(&self, room_id: &str) -> Option<OutgoingChange> {
        let inner = self.inner.lock().await;
        let first = inner.state.rooms.get(room_id)?.changes.first()?;
        (first.retry_at_ms <= now_ms()).then(|| first.clone())
    }

    /// The relay took a change: it applies to the message as any member's would.
    async fn change_taken(&self, room_id: &str, outgoing: &OutgoingChange, accepted: Accepted) {
        let outcome = {
            let mut inner = self.inner.lock().await;
            if let Some(room) = inner.state.rooms.get_mut(room_id) {
                room.changes.retain(|waiting| waiting.id != outgoing.id);
            }
            let me = self.device_id();
            let outcome = inner.on_change(room_id, accepted.seq, &me, outgoing.change.clone());
            self.persist(&inner);
            outcome
        };
        self.deliver(outcome).await;
    }

    async fn postpone_change(&self, room_id: &str, id: &str) {
        let mut inner = self.inner.lock().await;
        let Some(waiting) = inner.state.rooms.get_mut(room_id).and_then(|room| room.changes.iter_mut().find(|change| change.id == id))
        else {
            return;
        };
        waiting.attempts += 1;
        waiting.retry_at_ms = now_ms() + retry_delay(waiting.attempts);
        self.persist(&inner);
    }

    /// The relay refused a change: it leaves the outbox and the message shows as before.
    async fn change_refused(&self, room_id: &str, outgoing: &OutgoingChange, error: &SdkError) {
        let view = {
            let mut inner = self.inner.lock().await;
            let Some(room) = inner.state.rooms.get_mut(room_id) else { return };
            room.changes.retain(|waiting| waiting.id != outgoing.id);
            let target = outgoing.change.target();
            let view = room.messages.iter().find(|message| message.id == target).map(|message| room.view(message, room.reached()));
            self.persist(&inner);
            view
        };
        let text = match &outgoing.change {
            Change::Edit(edit) => Some(edit.text.clone()),
            _ => None,
        };
        let (message_id, change) = (outgoing.change.target().to_string(), outgoing.change.name().to_string());
        let reason = error.to_string();
        self.host.on_event(ClientEvent::ChangeRefused { room_id: room_id.to_string(), message_id, change, text, reason });
        if let Some(message) = view {
            self.host.on_event(ClientEvent::MessageUpdated { message });
        }
    }
}
