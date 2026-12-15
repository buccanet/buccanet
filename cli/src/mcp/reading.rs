//! How an agent reads a room: each message on its lines, with the file of each attachment that
//! landed on this machine, and the newest photos as images beside the text when the harness
//! shows tool images.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use buccanet_agent::{Paths, attachment_label, text};
use buccanet_sdk::{AttachmentKind, ChatMessage, Client, TransferState};
use serde_json::json;

use super::tools::{ToolContext, ToolImage, ToolOutput};
use crate::attachment_files::AttachmentFiles;
use crate::commands::output::kind_label;

/// Images a read returns beside its text, the newest ones.
const IMAGES_MAX: usize = 4;
/// Largest image a read returns, so its base64 stays under the 5 MB a model takes per image.
const IMAGE_MAX_BYTES: u64 = 3_500_000;
/// The image types models read.
const IMAGE_TYPES: [&str; 4] = ["image/jpeg", "image/png", "image/gif", "image/webp"];

/// A message as an agent reads it: its seq, its id for the message tools, its author, what it
/// answers, its text, the files of its attachments, and its poll, event or reactions.
pub fn format_message(message: &ChatMessage, paths: &Paths) -> String {
    if let Some(system) = &message.system {
        return format!("#{} ({})", message.seq, crate::commands::output::system_line(system));
    }
    let shared = if message.shared { " (shared history)" } else { "" };
    let answering =
        message.reply_to.as_ref().map(|quote| format!(" answering {} ({})", quote.id, text::line(&quote.excerpt))).unwrap_or_default();
    let mut line = format!(
        "#{} id={} {} ({}){shared}{answering}: {}",
        message.seq,
        message.id,
        text::line(&message.author_name),
        kind_label(message.author_kind),
        text::indented(&message.text)
    );
    if let Some(attached) = attached_line(message, paths) {
        line.push_str(&format!("\n  {attached}"));
    }
    if let Some(poll) = &message.poll {
        let options: Vec<String> =
            poll.options.iter().enumerate().map(|(n, option)| format!("{n}: {} ({})", option.text, option.votes)).collect();
        line.push_str(&format!("\n  poll{}: {}", if poll.closed { " (closed)" } else { "" }, options.join(", ")));
    }
    if !message.reactions.is_empty() {
        let reactions: Vec<String> = message.reactions.iter().map(|count| format!("{} {}", count.emoji, count.count)).collect();
        line.push_str(&format!("\n  reactions: {}", reactions.join(" ")));
    }
    line
}

/// `attached: image at <path>, file report.pdf (still downloading)`, for a message with attachments.
pub fn attached_line(message: &ChatMessage, paths: &Paths) -> Option<String> {
    let labels: Vec<String> = message
        .attachments
        .iter()
        .map(|attachment| text::line(&attachment_label(attachment, paths.get(&attachment.id).map(String::as_str))))
        .collect();
    (!labels.is_empty()).then(|| format!("attached: {}", labels.join(", ")))
}

pub(super) async fn read_messages(ctx: &ToolContext, room: String, after: u64, limit: usize) -> ToolOutput {
    let messages = match ctx.client.messages(&room, after).await {
        Ok(messages) => messages,
        Err(error) => return ToolOutput::failed(error.to_string()),
    };
    if let Some(newest) = messages.last() {
        let _ = ctx.client.mark_read(&room, newest.seq).await;
    }
    let recent: Vec<ChatMessage> = messages.into_iter().rev().take(limit).rev().collect();
    let paths = AttachmentFiles::new(&ctx.profile_dir).paths(&ctx.client, &recent).await;
    let text = if recent.is_empty() {
        "No messages.".to_string()
    } else {
        recent.iter().map(|message| format_message(message, &paths)).collect::<Vec<_>>().join("\n")
    };
    let images = images_of(&ctx.client, &recent).await;
    let structured = json!({ "roomId": room, "messages": recent, "files": paths });
    ToolOutput { images, ..ToolOutput::ok(text, structured) }
}

/// The newest photos of `messages` that landed, in a type and size a model reads, oldest first.
async fn images_of(client: &Client, messages: &[ChatMessage]) -> Vec<ToolImage> {
    let readable = messages.iter().rev().flat_map(|message| message.attachments.iter().rev()).filter(|attachment| {
        attachment.kind == AttachmentKind::Image
            && attachment.state == TransferState::Ready
            && attachment.size <= IMAGE_MAX_BYTES
            && IMAGE_TYPES.contains(&attachment.mime.as_str())
    });
    let mut images = Vec::new();
    for attachment in readable.take(IMAGES_MAX) {
        if let Some(bytes) = client.media(&attachment.id).await {
            images.push(ToolImage { mime: attachment.mime.clone(), data: STANDARD.encode(bytes) });
        }
    }
    images.reverse();
    images
}

#[cfg(test)]
mod tests {
    use buccanet_sdk::AttachmentView;
    use serde_json::Value;

    use super::*;

    fn attachment(id: &str, kind: AttachmentKind, name: Option<&str>, state: TransferState) -> AttachmentView {
        AttachmentView {
            id: id.into(),
            kind,
            mime: "image/png".into(),
            name: name.map(str::to_string),
            size: 10,
            width: None,
            height: None,
            duration_ms: None,
            waveform: Vec::new(),
            state,
            done: 0,
            total: 1,
        }
    }

    #[test]
    fn a_read_names_each_file_or_why_it_is_not_there_and_shows_images() {
        let photo = attachment("a", AttachmentKind::Image, None, TransferState::Ready);
        let report = attachment("b", AttachmentKind::File, Some("report.pdf"), TransferState::Downloading);
        let message = ChatMessage { attachments: vec![photo, report], ..ChatMessage::default() };
        let paths = Paths::from([("a".to_string(), "/p/files/a.png".to_string())]);
        assert_eq!(
            attached_line(&message, &paths).as_deref(),
            Some("attached: image at /p/files/a.png, file report.pdf (still downloading)")
        );
        assert_eq!(attached_line(&ChatMessage::default(), &paths), None);
        let image = ToolImage { mime: "image/png".into(), data: "AA==".into() };
        let content = ToolOutput { images: vec![image], ..ToolOutput::ok("#1 photo", Value::Null) }.content();
        assert_eq!((content[0]["type"].as_str(), content[1]["type"].as_str()), (Some("text"), Some("image")));
        assert_eq!((content[1]["mimeType"].as_str(), content[1]["data"].as_str()), (Some("image/png"), Some("AA==")));
    }
}
