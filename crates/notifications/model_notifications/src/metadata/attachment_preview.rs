//! What a channel message notification says when the message has no text.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// What a message attachment is, as a notification about the message names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum MessageAttachmentKind {
    /// A picture.
    Image,
    /// A video.
    Video,
    /// A recorded voice memo.
    VoiceMemo,
    /// Anything else, such as an uploaded file or a document. A kind added
    /// later reads as this one.
    #[serde(other)]
    File,
}

/// The preview of a message that has attachments and no text, when what they
/// are isn't known.
pub(super) const ATTACHMENT_ONLY_PREVIEW: &str = "Sent an attachment";

/// What a channel message without text says it sent: "Sent an image",
/// "Sent 3 images", "Sent 2 attachments" for a mix; `None` for a message that
/// attached nothing, such as one that is only a quote.
pub(super) fn attachment_preview(kinds: &[MessageAttachmentKind]) -> Option<String> {
    let (first, rest) = kinds.split_first()?;
    let count = kinds.len();
    let (one, many) = if rest.iter().all(|kind| kind == first) {
        match first {
            MessageAttachmentKind::Image => ("an image", "images"),
            MessageAttachmentKind::Video => ("a video", "videos"),
            MessageAttachmentKind::VoiceMemo => ("a voice memo", "voice memos"),
            MessageAttachmentKind::File => ("a file", "files"),
        }
    } else {
        ("an attachment", "attachments")
    };
    Some(if count == 1 {
        format!("Sent {one}")
    } else {
        format!("Sent {count} {many}")
    })
}
