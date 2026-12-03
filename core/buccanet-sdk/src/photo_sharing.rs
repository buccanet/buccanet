//! Where photos go: this device's own to each of its rooms once per version, every member's to a
//! member an admin just let in, and a photo received from another device of the person to that
//! device's own rooms. A changed photo shows as `RoomUpdated` for each room the device is in, and
//! as `ContactsUpdated` when it belongs to a contact.

use buccanet_protocol::envelope::Envelope;
use buccanet_protocol::person::verify_chain;
use buccanet_protocol::photo::{Photo, check_image};

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::events::ClientEvent;
use crate::photos::{SiblingPhoto, sign_own, verified};
use crate::processing::{Action, Outcome};

impl Inner {
    /// Keeps a photo the room's tree vouches for, and takes the photo of another device of the
    /// person as this device's own.
    pub(crate) fn on_photo(&mut self, room_id: &str, photo: Photo) -> Outcome {
        let me = self.state.identity.device_id.clone();
        let sibling = photo.device_id != me && self.is_sibling(room_id, &photo.device_id);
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

    /// Another device of the person: one of its roster, or a member of its devices room, where
    /// a device just linked waits for the roster that lists it.
    fn is_sibling(&self, room_id: &str, device_id: &str) -> bool {
        let roster = self.state.person.as_ref().and_then(|person| verify_chain(&person.chain).ok());
        roster.is_some_and(|roster| roster.device(device_id).is_some()) || self.devices_room().as_deref() == Some(room_id)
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

    /// Signs and keeps this device's photo at `version`.
    fn set_own_photo(&mut self, version: u64, bytes: Vec<u8>) -> Result<Outcome, SdkError> {
        let me = self.state.identity.device_id.clone();
        let photo = sign_own(&self.mls, &me, version, bytes)?;
        self.state.photos.keep(photo);
        Ok(self.photo_changed(&me))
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
}

impl Client {
    /// Sets this device's photo, a JPEG, PNG or WebP image of 64 KB at most, and sends it to
    /// every room of the device. The person's other devices take it too. Returns the photo's id.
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
            let version = inner.state.photos.next_version(&inner.state.identity.device_id);
            let outcome = inner.set_own_photo(version, bytes)?;
            self.persist(&inner);
            outcome
        };
        self.deliver(outcome).await;
        self.announce_photos().await
    }

    /// Sends this device's photo to every room that has not seen its current version. A room
    /// where this device is alone gets none: the admin's share passes it to whoever joins.
    pub(crate) async fn announce_photos(&self) -> Result<(), SdkError> {
        let rooms: Vec<String> = {
            let mut inner = self.inner.lock().await;
            let Some(version) = inner.own_photo_record().map(|photo| photo.version) else { return Ok(()) };
            let unseen = inner.state.rooms.values_mut().filter(|room| room.photo_announced < version);
            let (alone, others): (Vec<_>, Vec<_>) = unseen.partition(|room| room.members.len() <= 1);
            alone.into_iter().for_each(|room| room.photo_announced = version);
            others.into_iter().map(|room| room.room_id.clone()).collect()
        };
        let mut failed = None;
        for room_id in rooms {
            if let Err(error) = self.announce_photo(&room_id).await {
                tracing::warn!("photo for room {room_id}: {error}");
                failed = failed.or(Some(error));
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// Sends this device's photo to a room, once per version.
    pub(crate) async fn announce_photo(&self, room_id: &str) -> Result<(), SdkError> {
        let Some(own) = self.inner.lock().await.own_photo_record() else { return Ok(()) };
        let version = own.version;
        {
            let mut inner = self.inner.lock().await;
            let room = inner.room_mut(room_id)?;
            if room.photo_announced >= version {
                return Ok(());
            }
            // A room that never saw a photo of this device has none to remove.
            if own.removed() && room.photo_announced == 0 {
                room.photo_announced = version;
                self.persist(&inner);
                return Ok(());
            }
        }
        self.send_envelope(room_id, &Envelope::Photo(own)).await?;
        let mut inner = self.inner.lock().await;
        inner.room_mut(room_id)?.photo_announced = version;
        self.persist(&inner);
        Ok(())
    }

    /// Passes every member's photo on, for a member the admin just let in, as far as the room's
    /// pace allows: each photo is one message of up to six presentations. This device's own photo
    /// counts as announced in the room, so its removal later reaches the room.
    pub(crate) async fn share_photos(&self, room_id: &str) {
        let photos: Vec<Photo> = {
            let inner = self.inner.lock().await;
            let Ok(room) = inner.room(room_id) else { return };
            let held = &inner.state.photos.held;
            room.members
                .iter()
                .filter_map(|member| held.get(&member.device_id))
                .filter(|held| held.id.is_some())
                .map(|held| held.photo.clone())
                .collect()
        };
        let me = self.device_id();
        for photo in photos {
            let (own, version) = (photo.device_id == me, photo.version);
            if let Err(error) = self.send_envelope(room_id, &Envelope::Photo(photo)).await {
                tracing::warn!("photos for room {room_id}: {error}");
                return;
            }
            if own {
                self.photo_shared(room_id, version).await;
            }
        }
    }

    /// Records that a room received this device's photo at `version`.
    async fn photo_shared(&self, room_id: &str, version: u64) {
        let mut inner = self.inner.lock().await;
        if let Ok(room) = inner.room_mut(room_id) {
            room.photo_announced = room.photo_announced.max(version);
            self.persist(&inner);
        }
    }
}
