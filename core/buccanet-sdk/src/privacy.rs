//! What a person shares with the members of its rooms. Typing and read positions are on or off
//! for this device. The photo and presence each have an audience: everyone, the person's
//! contacts, or nobody. An audience is the person's setting, which its devices share through
//! their devices room as they share other settings (`prefs.rs`).
//!
//! MLS seals each message for every member of a room, so a device keeps an audience room by
//! room, in what it sends: a room is within an audience when each of its members is a device of
//! the person or, for contacts, a device of a contact. Photos follow it in `photo_sharing.rs`,
//! heartbeats in `presence.rs`.

use buccanet_protocol::devices::PrefEntry;
use buccanet_protocol::kind::RoomKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::client::{Client, Inner};
use crate::events::MemberInfo;
use crate::prefs::Pref;
use crate::processing::Outcome;
use crate::room_state::RoomState;

/// Who receives the person's photo or presence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Audience {
    #[default]
    Everyone,
    /// The rooms whose members are all contacts of the person or its own devices.
    Contacts,
    /// Only the person's own devices.
    Nobody,
}

/// What this device shares. Typing, read positions and presence are reciprocal, as in Signal: a
/// device that does not share its typing or its read position, or whose presence reaches
/// nobody, sees nobody else's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "SavedPrivacy")]
pub struct Privacy {
    pub share_typing: bool,
    pub share_read: bool,
    /// The rooms that hear this device's heartbeats, which carry its presence and steps.
    pub presence: Audience,
    /// The rooms that get the person's photo; the others get its removal.
    pub photo: Audience,
}

impl Default for Privacy {
    fn default() -> Self {
        Self { share_typing: true, share_read: true, presence: Audience::Everyone, photo: Audience::Everyone }
    }
}

impl Privacy {
    /// False when presence reaches nobody: this device then shows nobody else's either.
    pub fn shares_presence(&self) -> bool {
        self.presence != Audience::Nobody
    }
}

/// Privacy as any version saved it. Before audiences, `sharePresence` turned presence on, for
/// everyone, or off, for nobody.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedPrivacy {
    #[serde(default = "shared")]
    share_typing: bool,
    #[serde(default = "shared")]
    share_read: bool,
    presence: Option<Audience>,
    share_presence: Option<bool>,
    #[serde(default)]
    photo: Audience,
}

fn shared() -> bool {
    true
}

impl From<SavedPrivacy> for Privacy {
    fn from(saved: SavedPrivacy) -> Self {
        let switched = |on: bool| if on { Audience::Everyone } else { Audience::Nobody };
        let presence = saved.presence.or(saved.share_presence.map(switched)).unwrap_or_default();
        Self { share_typing: saved.share_typing, share_read: saved.share_read, presence, photo: saved.photo }
    }
}

/// True when every member is within `audience`: a device of the person, or for contacts a
/// device of a contact. A member whose person card has not arrived yet counts as no contact
/// until it does.
pub fn reaches(audience: Audience, members: &[MemberInfo], is_contact: impl Fn(&str) -> bool) -> bool {
    members.iter().all(|member| match audience {
        Audience::Everyone => true,
        Audience::Contacts => member.own || member.person_id.as_deref().is_some_and(&is_contact),
        Audience::Nobody => member.own,
    })
}

impl Inner {
    /// True when a room is within `audience`. The devices room always is: whoever joins it was
    /// let in as a device of the person, even before the roster lists it.
    pub(crate) fn reaches(&self, room: &RoomState, audience: Audience) -> bool {
        let devices = matches!(room.kind, Some(RoomKind::Devices { .. }));
        devices || reaches(audience, &room.members, |person_id| self.state.contacts.holds(person_id))
    }

    /// Takes an audience the person chose on any of its devices. A new photo audience signs the
    /// photo again under fresh versions, so every room learns what it may show.
    pub(crate) fn apply_audience(&mut self, pref: &Pref, value: &Value) -> Outcome {
        let Ok(audience) = serde_json::from_value::<Audience>(value.clone()) else { return Outcome::default() };
        match pref {
            Pref::PresenceAudience => self.state.privacy.presence = audience,
            Pref::PhotoAudience if self.state.privacy.photo != audience => {
                self.state.privacy.photo = audience;
                return self.remint_photo();
            }
            _ => {}
        }
        Outcome::default()
    }

    /// Records the audiences as settings when no device of the person changed them yet, so a
    /// device just linked takes them with the other settings.
    pub(crate) fn record_audiences(&mut self) {
        let me = self.state.identity.device_id.clone();
        let privacy = self.state.privacy;
        for (pref, audience) in [(Pref::PresenceAudience, privacy.presence), (Pref::PhotoAudience, privacy.photo)] {
            if !self.state.prefs.entries.contains_key(&pref.key()) {
                self.state.prefs.set(&pref, audience_value(audience), &me);
            }
        }
    }

    /// Records a changed audience as the person's setting and applies it here.
    fn change_audience(&mut self, pref: Pref, audience: Audience) -> Outcome {
        let me = self.state.identity.device_id.clone();
        let entry: PrefEntry = self.state.prefs.set(&pref, audience_value(audience), &me);
        self.apply_pref(&entry)
    }
}

fn audience_value(audience: Audience) -> Value {
    serde_json::json!(audience)
}

impl Client {
    pub async fn privacy(&self) -> Privacy {
        self.inner.lock().await.state.privacy
    }

    /// Changes what this device shares. The audiences are the person's, so its other devices
    /// take them. A narrower photo audience sends the rooms it leaves out a removal, which clears
    /// the copies their members hold. A narrower presence audience stops the heartbeats to the
    /// rooms it leaves out, whose members stop showing the presence once the heartbeat window
    /// (`PRESENCE_TTL_MS`) passes.
    pub async fn set_privacy(&self, privacy: Privacy) {
        let outcome = {
            let mut inner = self.inner.lock().await;
            let held = inner.state.privacy;
            inner.state.privacy.share_typing = privacy.share_typing;
            inner.state.privacy.share_read = privacy.share_read;
            let mut outcome = Outcome::default();
            if privacy.presence != held.presence {
                outcome.extend(inner.change_audience(Pref::PresenceAudience, privacy.presence));
            }
            if privacy.photo != held.photo {
                outcome.extend(inner.change_audience(Pref::PhotoAudience, privacy.photo));
            }
            self.persist(&inner);
            outcome
        };
        self.deliver(outcome).await;
        self.share_prefs().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(device_id: &str, person_id: Option<&str>, own: bool) -> MemberInfo {
        MemberInfo { person_id: person_id.map(str::to_string), own, ..MemberInfo::unverified(device_id) }
    }

    #[test]
    fn a_room_is_within_contacts_when_every_member_is_a_contact_or_an_own_device() {
        let is_contact = |person_id: &str| person_id == "bob";
        let (me, my_phone) = (member("me", Some("ada"), true), member("phone", Some("ada"), true));
        let (bob, eve, unknown) = (member("bob-1", Some("bob"), false), member("eve-1", Some("eve"), false), member("x", None, false));
        let direct = [me.clone(), my_phone.clone(), bob.clone()];
        assert!(reaches(Audience::Contacts, &direct, is_contact), "a direct chat with a contact");
        assert!(!reaches(Audience::Contacts, &[me.clone(), eve.clone()], is_contact), "a direct chat with someone else");
        assert!(!reaches(Audience::Contacts, &[me.clone(), bob.clone(), eve.clone()], is_contact), "a group with one stranger");
        assert!(!reaches(Audience::Contacts, &[me.clone(), unknown.clone()], is_contact), "a member whose card is unknown");
        assert!(reaches(Audience::Nobody, &[me.clone(), my_phone.clone()], is_contact), "the person's own devices");
        assert!(!reaches(Audience::Nobody, &direct, is_contact), "nobody leaves out contacts too");
        assert!(reaches(Audience::Everyone, &[me, eve, unknown], is_contact));
    }

    #[test]
    fn presence_switched_off_before_audiences_reaches_nobody() {
        let old = |on: bool| serde_json::json!({ "shareTyping": true, "shareRead": false, "sharePresence": on });
        let off: Privacy = serde_json::from_value(old(false)).unwrap();
        assert_eq!(off, Privacy { share_read: false, presence: Audience::Nobody, ..Privacy::default() });
        let on: Privacy = serde_json::from_value(old(true)).unwrap();
        assert_eq!((on.presence, on.photo), (Audience::Everyone, Audience::Everyone));
        let current = Privacy { presence: Audience::Contacts, photo: Audience::Nobody, ..Privacy::default() };
        let saved = serde_json::to_value(current).unwrap();
        assert_eq!(saved["presence"], "contacts");
        assert_eq!(serde_json::from_value::<Privacy>(saved).unwrap(), current);
    }
}
