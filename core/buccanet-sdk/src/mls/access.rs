//! The epoch access token, exported from the group's key schedule: every member of an epoch
//! derives the same token, and nobody outside the epoch can.

use buccanet_protocol::access::{ACCESS_BYTES, ACCESS_LABEL};
use buccanet_protocol::crypto::AEAD_KEY_BYTES;
use buccanet_protocol::signal::SIGNALS_LABEL;
use openmls_traits::OpenMlsProvider;

use super::MlsEngine;
use crate::error::SdkError;

impl MlsEngine {
    /// The access token of the group's current epoch.
    pub fn access(&self, group_id: &[u8]) -> Result<Vec<u8>, SdkError> {
        self.load(group_id)?.export_secret(self.provider.crypto(), ACCESS_LABEL, group_id, ACCESS_BYTES).map_err(SdkError::mls)
    }

    /// The key of the current epoch's signals (`buccanet_protocol::signal`). Exporting it changes
    /// nothing in the group.
    pub fn signals_key(&self, group_id: &[u8]) -> Result<Vec<u8>, SdkError> {
        self.load(group_id)?.export_secret(self.provider.crypto(), SIGNALS_LABEL, group_id, AEAD_KEY_BYTES).map_err(SdkError::mls)
    }

    /// The access token of the epoch the group's pending commit opens, before it is merged.
    pub fn pending_access(&self, group_id: &[u8]) -> Result<Vec<u8>, SdkError> {
        let group = self.load(group_id)?;
        let staged = group.pending_commit().ok_or_else(|| SdkError::Mls("no commit is pending".into()))?;
        staged.export_secret(self.provider.crypto(), ACCESS_LABEL, group_id, ACCESS_BYTES).map_err(SdkError::mls)
    }

    /// The group's current epoch.
    pub fn epoch(&self, group_id: &[u8]) -> Result<u64, SdkError> {
        Ok(self.load(group_id)?.epoch().as_u64())
    }
}

#[cfg(test)]
mod tests {
    use buccanet_protocol::api::RoomPolicy;
    use buccanet_protocol::control::RoomSettings;

    use crate::mls::{ExpectedJoiner, Incoming, MlsEngine};

    fn engine(id: &str) -> MlsEngine {
        MlsEngine::new(id, MlsEngine::new_signer().unwrap()).unwrap()
    }

    #[test]
    fn members_of_an_epoch_share_its_token_and_a_commit_announces_the_next_one() {
        let (ada, bob) = (engine("ada"), engine("bob"));
        ada.create_group(b"room", RoomSettings { policy: RoomPolicy::default(), listed: false }, None).unwrap();
        let first = ada.access(b"room").unwrap();
        let expected = ExpectedJoiner { device_id: "bob", pinned_key: None };
        let (_, welcome) = ada.add_member(b"room", &bob.key_package().unwrap(), expected).unwrap();
        let announced = ada.pending_access(b"room").unwrap();
        ada.merge_pending(b"room").unwrap();
        bob.join(&welcome).unwrap();
        assert_eq!(ada.access(b"room").unwrap(), announced);
        assert_eq!(bob.access(b"room").unwrap(), announced);
        assert_ne!(announced, first);
        assert_eq!((ada.epoch(b"room").unwrap(), bob.epoch(b"room").unwrap()), (1, 1));
        let signals = ada.signals_key(b"room").unwrap();
        assert_eq!(bob.signals_key(b"room").unwrap(), signals);
        assert_ne!(signals, ada.access(b"room").unwrap()[..16]);

        let sent = bob.encrypt(b"room", b"hello").unwrap();
        assert!(matches!(bob.process(b"room", &sent).unwrap(), Incoming::Own));
        assert!(matches!(ada.process(b"room", &sent).unwrap(), Incoming::Application { .. }));
        assert_eq!(ada.signals_key(b"room").unwrap(), signals, "a message leaves the epoch's signal key as it is");

        let carol = engine("carol");
        let expected = ExpectedJoiner { device_id: "carol", pinned_key: None };
        ada.add_member(b"room", &carol.key_package().unwrap(), expected).unwrap();
        ada.merge_pending(b"room").unwrap();
        assert_ne!(ada.signals_key(b"room").unwrap(), signals, "the next epoch has its own key");
    }
}
