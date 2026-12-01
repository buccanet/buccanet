//! The device's anonymous day credential: taken from the relay once a day, then presented to
//! post, to ask to join and to create rooms, each presentation with the next counter of its
//! context, so the relay counts the device's pace without learning which device it is.

use buccanet_credentials::{Credential, Issuance, IssuerPublic};
use buccanet_protocol::api::IssueCredential;

use crate::client::{Client, Inner};
use crate::error::SdkError;
use crate::state::{RelayKeys, Wallet};
use crate::time::now_secs;

/// Minutes a posting counter is kept after its minute, for clocks a little apart.
const POST_COUNTERS_KEPT: u64 = 3;

fn credential_error(error: buccanet_credentials::CredentialError) -> SdkError {
    SdkError::State(format!("credential: {error}"))
}

/// The minute a posting context counts in, from its bytes (`post\0<room>\0<minute>`).
fn post_minute(context: &str) -> Option<u64> {
    context.strip_prefix("post\0")?.rsplit('\0').next()?.parse().ok()
}

impl Wallet {
    /// The next counter to present in `context`, or None once the limit is reached.
    fn next(&mut self, context: &str, limit: u32) -> Option<u32> {
        let now = now_secs() / 60;
        self.counters.retain(|key, _| post_minute(key).is_none_or(|minute| minute + POST_COUNTERS_KEPT >= now));
        let counter = self.counters.entry(context.to_string()).or_insert(0);
        if *counter >= limit {
            return None;
        }
        *counter += 1;
        Some(*counter - 1)
    }
}

impl Inner {
    /// The relay's keys, as this device pinned them.
    pub(crate) fn relay_keys(&self) -> Result<&RelayKeys, SdkError> {
        self.state.relay.as_ref().ok_or_else(|| SdkError::State("this device has not pinned its relay's keys".into()))
    }
}

impl Client {
    /// Today's credential, taken from the relay when the one held is from another day.
    async fn todays_credential(&self) -> Result<Credential, SdkError> {
        let today = now_secs() / 86_400;
        let (held, issuer) = {
            let inner = self.inner.lock().await;
            let held = (inner.state.wallet.day == today).then(|| inner.state.wallet.credential.clone());
            (held, inner.relay_keys()?.credential_key.clone())
        };
        if let Some(bytes) = held.filter(|bytes| !bytes.is_empty()) {
            return Credential::from_bytes(&bytes).map_err(credential_error);
        }
        let issuance = Issuance::start(&IssuerPublic::from_bytes(&issuer).map_err(credential_error)?).map_err(credential_error)?;
        let issued = self.relay.credential(&IssueCredential { request: issuance.request.clone() }).await?;
        let credential = issuance.finish(&issued.reply).map_err(credential_error)?;
        let mut inner = self.inner.lock().await;
        inner.state.wallet = Wallet { day: issued.day, credential: credential.to_bytes(), counters: Default::default() };
        self.persist(&inner);
        Ok(credential)
    }

    /// `count` presentations in `context` under `limit`, each with its own counter.
    pub(crate) async fn present(&self, context: &[u8], limit: u32, count: usize) -> Result<Vec<Vec<u8>>, SdkError> {
        let credential = self.todays_credential().await?;
        let key = String::from_utf8_lossy(context).into_owned();
        let counters: Vec<u32> = {
            let mut inner = self.inner.lock().await;
            let counters = (0..count).map(|_| inner.state.wallet.next(&key, limit)).collect::<Option<Vec<u32>>>();
            self.persist(&inner);
            counters.ok_or_else(|| SdkError::Paced("this device reached the relay's pace here; wait a little".into()))?
        };
        counters.into_iter().map(|counter| credential.present(context, counter, limit).map_err(credential_error)).collect()
    }

    /// Forgets the credential held, after the relay said it is from another day.
    pub(crate) async fn drop_credential(&self) {
        let mut inner = self.inner.lock().await;
        inner.state.wallet = Wallet::default();
        self.persist(&inner);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_stop_at_the_limit_and_old_minutes_are_forgotten() {
        let mut wallet = Wallet::default();
        let now = now_secs() / 60;
        let context = format!("post\0room\0{now}");
        assert_eq!((wallet.next(&context, 2), wallet.next(&context, 2), wallet.next(&context, 2)), (Some(0), Some(1), None));
        wallet.counters.insert(format!("post\0room\0{}", now - 10), 4);
        wallet.counters.insert(format!("join\0room\0{}", 20_000), 1);
        wallet.next(&context, 2);
        assert_eq!(wallet.counters.len(), 2);
    }
}
