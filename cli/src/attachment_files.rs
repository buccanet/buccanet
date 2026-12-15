//! The files an agent opens for the attachments it receives. The SDK keeps the bytes of each
//! attachment in the profile's media store (`<profile>/media`), under a key with no extension.
//! An agent's tools pick a reader by a file's extension, so once an attachment has landed and
//! its hash checked out, this module writes a copy named `<attachment id>.<extension>` in
//! `<profile>/files`, readable by the profile's owner only. A copy whose attachment left the
//! store, as one deleted for everyone, goes at the next read or wake.

use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use buccanet_agent::Paths;
use buccanet_sdk::media_store::media_key;
use buccanet_sdk::{AttachmentView, ChatMessage, Client, TransferState};

use crate::profile::write_private;

/// The extension of a file by its MIME type, for an attachment whose name gives none.
const EXTENSIONS: &[(&str, &str)] = &[
    ("image/jpeg", "jpg"),
    ("image/png", "png"),
    ("image/webp", "webp"),
    ("image/gif", "gif"),
    ("image/heic", "heic"),
    ("audio/ogg", "ogg"),
    ("audio/opus", "opus"),
    ("audio/mpeg", "mp3"),
    ("audio/mp4", "m4a"),
    ("audio/aac", "aac"),
    ("audio/wav", "wav"),
    ("audio/webm", "weba"),
    ("video/mp4", "mp4"),
    ("video/quicktime", "mov"),
    ("video/webm", "webm"),
    ("application/pdf", "pdf"),
    ("application/zip", "zip"),
    ("application/json", "json"),
    ("text/plain", "txt"),
    ("text/markdown", "md"),
    ("text/csv", "csv"),
];

/// Longest extension taken from an attachment's name.
const EXTENSION_MAX_CHARS: usize = 8;

/// Where a profile's media store keeps attachments.
pub fn media_dir(profile_dir: &Path) -> PathBuf {
    profile_dir.join("media")
}

/// The extension of an attachment's file: its name's, else its MIME type's, else `bin`.
fn extension(attachment: &AttachmentView) -> String {
    let named = attachment.name.as_deref().and_then(|name| name.rsplit_once('.')).map(|(_, extension)| extension.to_ascii_lowercase());
    let fits =
        |extension: &String| (1..=EXTENSION_MAX_CHARS).contains(&extension.len()) && extension.bytes().all(|b| b.is_ascii_alphanumeric());
    let mime = attachment.mime.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let by_mime = EXTENSIONS.iter().find(|(known, _)| *known == mime).map(|(_, extension)| extension.to_string());
    named.filter(fits).or(by_mime).unwrap_or_else(|| "bin".into())
}

/// The name of an attachment's file, for an id that names a file safely.
fn file_name(attachment: &AttachmentView) -> Option<String> {
    let safe = !attachment.id.is_empty() && attachment.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    safe.then(|| format!("{}.{}", attachment.id, extension(attachment)))
}

/// The copies of a profile's attachments that its agent opens.
pub struct AttachmentFiles {
    dir: PathBuf,
    media: PathBuf,
}

impl AttachmentFiles {
    pub fn new(profile_dir: &Path) -> Self {
        Self { dir: profile_dir.join("files"), media: media_dir(profile_dir) }
    }

    /// The file of an attachment that landed whole, written from the media store on first use.
    pub async fn path(&self, client: &Client, attachment: &AttachmentView) -> Option<PathBuf> {
        if attachment.state != TransferState::Ready {
            return None;
        }
        let path = self.dir.join(file_name(attachment)?);
        if path.exists() {
            return Some(path);
        }
        let bytes = client.media(&attachment.id).await?;
        let written = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.dir).and_then(|()| write_private(&path, &bytes));
        match written {
            Ok(()) => Some(path),
            Err(error) => {
                tracing::warn!(%error, "attachment file not written");
                None
            }
        }
    }

    /// The files of the attachments of `messages` that landed, by attachment id.
    pub async fn paths(&self, client: &Client, messages: &[ChatMessage]) -> Paths {
        self.prune();
        let mut paths = Paths::new();
        for attachment in messages.iter().flat_map(|message| &message.attachments) {
            if let Some(path) = self.path(client, attachment).await {
                paths.insert(attachment.id.clone(), path.display().to_string());
            }
        }
        paths
    }

    /// Deletes the copies whose attachment left the media store.
    fn prune(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return };
        for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
            let id = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
            if !self.media.join(media_key(id)).exists() {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use buccanet_sdk::AttachmentKind;

    use super::*;

    fn view(mime: &str, name: Option<&str>) -> AttachmentView {
        AttachmentView {
            id: "Qk3x_9-aZ0bC1dE2fG3hI4".into(),
            kind: AttachmentKind::File,
            mime: mime.into(),
            name: name.map(str::to_string),
            size: 1,
            width: None,
            height: None,
            duration_ms: None,
            waveform: Vec::new(),
            state: TransferState::Ready,
            done: 1,
            total: 1,
        }
    }

    #[test]
    fn a_file_is_named_by_its_attachment_and_keeps_a_readable_extension() {
        assert_eq!(file_name(&view("image/jpeg", None)).as_deref(), Some("Qk3x_9-aZ0bC1dE2fG3hI4.jpg"));
        assert_eq!(extension(&view("application/octet-stream", Some("Report.PDF"))), "pdf");
        assert_eq!(extension(&view("audio/ogg; codecs=opus", None)), "ogg");
        assert_eq!(extension(&view("application/pdf", Some("notes.../../x y"))), "pdf", "a name's odd ending is not taken");
        assert_eq!(extension(&view("application/x-unknown", None)), "bin");
        assert_eq!(file_name(&AttachmentView { id: "../x".into(), ..view("image/png", None) }), None);
    }
}
