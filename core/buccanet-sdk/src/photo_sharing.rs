//! Where photos go: this device's own to each of its rooms as its audience allows, every
//! member's open photo to a member an admin just let in, and a photo received from another
//! device of the person, in their devices room, to that device's own rooms. A changed photo
//! shows as `RoomUpdated` for each room the device is in, and as `ContactsUpdated` when it
//! belongs to a contact.
//!
//! Each device decides only its own photo, room by room: the photo where its audience reaches
//! (`privacy.rs`), else the removal one version below it (`photos.rs`). A room that moves out of
//! the audience after it showed the photo needs a removal above that photo, so the device signs
//! its photo again under fresh versions, and every room hears the new record.
//!
//! An admin passing photos on to a member it let in cannot simply pass each record as its owner
//! last sent it in the room: the owner chose that record for the members before the newcomer,
//! and a photo limited to contacts would reach a newcomer who is none. So the admin passes only
//! open photos, the ones their owners send to every room; a limited photo carries `limited`, and
//! its owner sends it again once it sees the newcomer, if the room is still within its audience.

use buccanet_protocol::envelope::Envelope;
use buccanet_protocol::photo::{Photo, check_image};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::{ClientEvent, MemberInfo};
use crate::photos::{Due, Sent, SiblingPhoto, sign_own, verified};
use crate::privacy::Audience;
use crate::processing::{Action, Outcome};
use crate::room_state::RoomState;

impl Inner {
    /// Keeps a photo the room's tree vouches for, and takes as this device's own the photo of
    /// another device of the person in their devices room. Elsewhere a removal from such a device
    /// may only withhold the photo from that room, so it changes nothing of the person's choice.
    pub(crate) fn on_photo(&mut self, room_id: &str, photo: Photo) -> Outcome {
        let me = self.state.identity.device_id.clone();
        let sibling = photo.device_id != me && self.devices_room().as_deref() == Some(room_id);
        if photo.device_id == me || (!sibling && !self.state.photos.newer(&photo)) {
            return Outcome::default();
        }
        let Some(group_id) = self.state.rooms.get(room_id).map(|room| room.group_id.clone()) else { return Outcome::default() };
        let leaves = match self.mls.members(&group_id) {
            Ok(leaves) => leaves,
            Err(error) => return Outcome::error(format!("room {room_id}: {error}")),
        };
        if !verified(&self.mls, &leaves, &photo) {
            return Outcome::default();
        }
        let mut outcome = Outcome::default();
        if sibling {
            outcome = self.follow_sibling(&photo);
        }
        if self.state.photos.keep(photo.clone()) {
            let dropped = self.state.photos.trim(&me);
            for device_id in dropped.iter().chain([&photo.device_id]) {
                outcome.events.extend(self.photo_changed(device_id).events);
            }
        }
        outcome
    }

    fn follow_sibling(&mut self, photo: &Photo) -> Outcome {
        let me = self.state.identity.device_id.clone();
        let SiblingPhoto::Adopt(version) = self.state.photos.take_sibling(&me, photo) else { return Outcome::default() };
        match self.set_own_photo(version, photo.bytes.clone()) {
            Ok(mut outcome) => {
                outcome.actions.push(Action::AnnouncePhotos);
                outcome
            }
            Err(error) => Outcome::error(format!("photo: {error}")),
        }
    }

    /// Signs `bytes` as this device's photo under its next version. With an audience narrower
    /// than everyone, it first signs the removal for the rooms left out, one version below.
    fn mint_own_photo(&mut self, bytes: Vec<u8>) -> Result<Outcome, SdkError> {
        let me = self.state.identity.device_id.clone();
        let version = self.state.photos.next_version(&me);
        let withheld = !bytes.is_empty() && self.state.privacy.photo != Audience::Everyone;
        self.state.photos.withheld = if withheld { Some(sign_own(&self.mls, &me, version, Vec::new())?) } else { None };
        self.set_own_photo(version + u64::from(withheld), bytes)
    }

    /// Signs and keeps this device's photo at `version`, limited when its audience is. A removal
    /// goes to every room, so it needs no withheld record.
    fn set_own_photo(&mut self, version: u64, bytes: Vec<u8>) -> Result<Outcome, SdkError> {
        let me = self.state.identity.device_id.clone();
        let mut photo = sign_own(&self.mls, &me, version, bytes)?;
        photo.limited = !photo.removed() && self.state.privacy.photo != Audience::Everyone;
        let photos = &mut self.state.photos;
        if photo.removed() || photos.withheld.as_ref().is_some_and(|withheld| withheld.version >= version) {
            photos.withheld = None;
        }
        photos.keep(photo);
        Ok(self.photo_changed(&me))
    }

    /// Signs the photo again under fresh versions, for an audience that changed, and has every
    /// room sent what it is owed.
    pub(crate) fn remint_photo(&mut self) -> Outcome {
        let Some(own) = self.own_photo_record().filter(|own| !own.removed()) else { return Outcome::default() };
        match self.mint_own_photo(own.bytes) {
            Ok(mut outcome) => {
                outcome.actions.push(Action::AnnouncePhotos);
                outcome
            }
            Err(error) => Outcome::error(format!("photo: {error}")),
        }
    }

    /// Shows a device's current photo in each room it is in, and in the contacts it belongs to.
    pub(crate) fn photo_changed(&mut self, device_id: &str) -> Outcome {
        let id = self.state.photos.id_of(device_id);
        let mut events = Vec::new();
        for room in self.state.rooms.values_mut() {
            let Some(member) = room.members.iter_mut().find(|member| member.device_id == device_id) else { continue };
            member.photo = id.clone();
            events.push(ClientEvent::RoomUpdated { room: room.info() });
        }
        let contacts = self.contact_list();
        if contacts.iter().any(|contact| contact.devices.iter().any(|device| device == device_id)) {
            events.push(ClientEvent::ContactsUpdated { contacts });
        }
        Outcome { events, actions: Vec::new() }
    }

    /// This device's signed photo, once it set or removed one.
    fn own_photo_record(&self) -> Option<Photo> {
        self.state.photos.held.get(&self.state.identity.device_id).map(|held| held.photo.clone())
    }

    /// What a room is owed of this device's photo. A room where this device is alone gets
    /// nothing: whoever joins gets the photo once the device sees them.
    fn photo_due(&self, room: &RoomState) -> Due {
        if room.members.len() <= 1 {
            return Due::Nothing;
        }
        let sent = Sent { version: room.photo_announced, hidden: room.photo_hidden, owed: room.photo_owed };
        self.state.photos.due(&self.state.identity.device_id, self.reaches(room, self.state.privacy.photo), sent)
    }

    /// The record each room is owed, after signing the photo again when a room needs a removal
    /// newer than the photo it showed.
    fn photo_dues(&mut self) -> Result<Vec<(String, Photo)>, SdkError> {
        let remint = self.state.rooms.values().any(|room| self.photo_due(room) == Due::Remint);
        if let Some(own) = self.own_photo_record().filter(|_| remint) {
            self.mint_own_photo(own.bytes)?;
        }
        let dues = self.state.rooms.values().map(|room| (room.room_id.clone(), self.photo_due(room)));
        Ok(dues.filter_map(|(room_id, due)| if let Due::Send(photo) = due { Some((room_id, photo)) } else { None }).collect())
    }

    /// After a room's members changed, which may move the room in or out of the photo's
    /// audience: a member that joined after a limited photo came here is owed it again.
    pub(crate) fn photo_after_members(&mut self, room_id: &str, before: &[MemberInfo]) -> Vec<Action> {
        let Some(own) = self.own_photo_record() else { return Vec::new() };
        let Some(room) = self.state.rooms.get_mut(room_id) else { return Vec::new() };
        let known = |members: &[MemberInfo]| -> Vec<(String, Option<String>, bool)> {
            members.iter().map(|member| (member.device_id.clone(), member.person_id.clone(), member.own)).collect()
        };
        if known(before) == known(&room.members) {
            return Vec::new();
        }
        let joined = room.members.iter().any(|member| before.iter().all(|old| old.device_id != member.device_id));
        if joined && own.limited && room.photo_announced == own.version && !room.photo_hidden {
            room.photo_owed = true;
        }
        vec![Action::AnnouncePhotos]
    }
}

/// Records that a room received `photo`.
fn mark_sent(room: &mut RoomState, photo: &Photo) {
    if photo.version >= room.photo_announced {
        (room.photo_announced, room.photo_hidden, room.photo_owed) = (photo.version, photo.removed(), false);
    }
}

impl Client {
    /// Sets this device's photo, a JPEG, PNG or WebP image of 64 KB at most, and sends it to
    /// the rooms of the device as its audience allows. The person's other devices take it too.
    /// Returns the photo's id.
    pub async fn set_photo(&self, bytes: Vec<u8>) -> Result<String, SdkError> {
        if bytes.is_empty() {
            return Err(SdkError::Invalid("a photo needs an image".into()));
        }
        check_image(&bytes).map_err(|error| SdkError::Invalid(error.to_string()))?;
        self.change_photo(bytes).await?;
        self.own_photo().await.ok_or_else(|| SdkError::State("the photo was not kept".into()))
    }

    /// Removes this device's photo in every room of the device and on the person's other devices.
    pub async fn remove_photo(&self) -> Result<(), SdkError> {
        if self.own_photo().await.is_none() {
            return Ok(());
        }
        self.change_photo(Vec::new()).await
    }

    /// The id of this device's photo: the hex SHA-256 of the image.
    pub async fn own_photo(&self) -> Option<String> {
        let inner = self.inner.lock().await;
        inner.state.photos.id_of(&inner.state.identity.device_id)
    }

    /// The image of a photo id that a member, a contact or this device shows.
    pub async fn photo(&self, id: &str) -> Option<Vec<u8>> {
        self.inner.lock().await.state.photos.bytes_of(id)
    }

    async fn change_photo(&self, bytes: Vec<u8>) -> Result<(), SdkError> {
        let outcome = {
            let mut inner = self.inner.lock().await;
            let outcome = inner.mint_own_photo(bytes)?;
            self.persist(&inner);
            outcome
        };
        self.deliver(outcome).await;
        self.announce_photos().await
    }

    /// Sends each room what it is owed of this device's photo.
    pub(crate) async fn announce_photos(&self) -> Result<(), SdkError> {
        let dues = {
            let mut inner = self.inner.lock().await;
            let dues = inner.photo_dues()?;
            self.persist(&inner);
            dues
        };
        let mut failed = None;
        for (room_id, photo) in dues {
            if let Err(error) = self.send_photo(&room_id, photo).await {
                tracing::warn!("photo for room {room_id}: {error}");
                failed = failed.or(Some(error));
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// Sends a room the record it is owed, unless another call sent it meanwhile.
    async fn send_photo(&self, room_id: &str, photo: Photo) -> Result<(), SdkError> {
        {
            let inner = self.inner.lock().await;
            if !matches!(inner.photo_due(inner.room(room_id)?), Due::Send(due) if due == photo) {
                return Ok(());
            }
        }
        self.send_envelope(room_id, &Envelope::Photo(photo.clone())).await?;
        let mut inner = self.inner.lock().await;
        mark_sent(inner.room_mut(room_id)?, &photo);
        self.persist(&inner);
        Ok(())
    }

    /// Passes the open photo of each other member on, for a member the admin just let in, as far
    /// as the room's pace allows: each photo is one message of up to six presentations. Photos
    /// limited to their owner's audience stay out. This device's own photo is owed to the room
    /// again, and goes as its audience allows.
    pub(crate) async fn share_photos(&self, room_id: &str) {
        let photos: Vec<Photo> = {
            let mut inner = self.inner.lock().await;
            let Ok(room) = inner.room(room_id) else { return };
            let (held, me) = (&inner.state.photos.held, &inner.state.identity.device_id);
            let others = room.members.iter().filter(|member| &member.device_id != me);
            let open = others.filter_map(|member| held.get(&member.device_id)).filter(|held| held.id.is_some() && !held.photo.limited);
            let photos = open.map(|held| held.photo.clone()).collect();
            if let Ok(room) = inner.room_mut(room_id) {
                room.photo_owed = true;
            }
            self.persist(&inner);
            photos
        };
        for photo in photos {
            if let Err(error) = self.send_envelope(room_id, &Envelope::Photo(photo)).await {
                tracing::warn!("photos for room {room_id}: {error}");
                return;
            }
        }
        if let Err(error) = self.announce_photos().await {
            tracing::warn!("photo: {error}");
        }
    }
}
