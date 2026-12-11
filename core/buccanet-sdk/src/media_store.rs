//! Where a device keeps the bytes of photos, videos, voice messages and files: the only lasting
//! copy, since the relay drops them with the log. Native apps name a folder and the core writes
//! files there; the web app hands an IndexedDB store through `buccanet-wasm`. Keys are paths of
//! URL safe base64 ids: `media/<attachment>` for a whole attachment, `part/<attachment>/<index>`
//! for a chunk on its way in or out.

use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
pub type StoreFuture<'a, T> = futures::future::BoxFuture<'a, T>;
#[cfg(target_arch = "wasm32")]
pub type StoreFuture<'a, T> = futures::future::LocalBoxFuture<'a, T>;

pub trait MediaStore: Send + Sync {
    fn put<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> StoreFuture<'a, Result<(), String>>;
    fn get<'a>(&'a self, key: &'a str) -> StoreFuture<'a, Option<Vec<u8>>>;
    fn delete<'a>(&'a self, key: &'a str) -> StoreFuture<'a, ()>;
}

/// The key of a whole attachment, and of one of its chunks.
pub fn media_key(attachment: &str) -> String {
    format!("media/{attachment}")
}

pub fn part_key(attachment: &str, index: u32) -> String {
    format!("part/{attachment}/{index}")
}

/// Files in a folder the app owns, one per key.
pub struct FileStore {
    root: PathBuf,
}

impl FileStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The file of a key, refusing a key that would leave the folder.
    fn path(&self, key: &str) -> Option<PathBuf> {
        let safe = key.split('/').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
        safe.then(|| key.split('/').fold(self.root.clone(), |path, part| path.join(part)))
    }
}

impl MediaStore for FileStore {
    fn put<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> StoreFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let path = self.path(key).ok_or_else(|| format!("bad media key {key}"))?;
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            let partial = path.with_extension("partial");
            std::fs::write(&partial, bytes).map_err(|error| error.to_string())?;
            std::fs::rename(&partial, &path).map_err(|error| error.to_string())
        })
    }

    fn get<'a>(&'a self, key: &'a str) -> StoreFuture<'a, Option<Vec<u8>>> {
        Box::pin(async move { std::fs::read(self.path(key)?).ok() })
    }

    fn delete<'a>(&'a self, key: &'a str) -> StoreFuture<'a, ()> {
        Box::pin(async move {
            if let Some(path) = self.path(key) {
                let _ = std::fs::remove_file(path);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn files_round_trip_and_keys_stay_in_their_folder() {
        let root = std::env::temp_dir().join(format!("buccanet-media-{}", crate::outbox::new_message_id()));
        let store = FileStore::new(&root);
        store.put(&part_key("Qk3x_9-aZ0bC1dE2fG3hI4", 2), vec![1, 2, 3]).await.unwrap();
        assert_eq!(store.get(&part_key("Qk3x_9-aZ0bC1dE2fG3hI4", 2)).await, Some(vec![1, 2, 3]));
        store.delete(&part_key("Qk3x_9-aZ0bC1dE2fG3hI4", 2)).await;
        assert_eq!(store.get(&part_key("Qk3x_9-aZ0bC1dE2fG3hI4", 2)).await, None);
        assert!(store.put("media/../escape", vec![1]).await.is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
