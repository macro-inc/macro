//! The attachment kinds behind the thread attachment flags and the Email
//! view's attachment filters.

use item_filters::ast::email::AttachmentKind;

/// MIME type prefixes behind the email filter's PDF attachment kind, from
/// the attachment kind the local Mail index also reads. Mirrors the web
/// client's attachment filters in `next-soup/filters/predicates.ts`.
pub const PDF_MIME_PREFIXES: &[&str] = AttachmentKind::Pdf.mime_prefixes();

/// MIME type prefixes behind the image attachment kind.
pub const IMAGE_MIME_PREFIXES: &[&str] = AttachmentKind::Image.mime_prefixes();

/// MIME type prefixes behind the document attachment kind.
pub const DOCUMENT_MIME_PREFIXES: &[&str] = AttachmentKind::Document.mime_prefixes();

/// A kind of attachment, by the MIME prefixes the thread attachment flags and
/// the Email view's attachment filters use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadAttachmentKind {
    /// PDF files.
    Pdf,
    /// Images.
    Image,
    /// Office documents, plain text and CSV.
    Document,
    /// Any attachment with a MIME type.
    Any,
}

impl ThreadAttachmentKind {
    /// The MIME type prefixes this kind matches; `Any` matches every type.
    pub fn mime_prefixes(self) -> &'static [&'static str] {
        match self {
            Self::Pdf => PDF_MIME_PREFIXES,
            Self::Image => IMAGE_MIME_PREFIXES,
            Self::Document => DOCUMENT_MIME_PREFIXES,
            Self::Any => &[""],
        }
    }
}

/// What one block range of `email_attachments` left to flag. A thread with
/// attachments in several ranges counts once in each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttachmentFlagBatch {
    /// Threads missing at least one flag their attachments in the range call for.
    pub missing: i64,
    /// Threads this batch flagged; the rest were locked by another transaction.
    pub flagged: i64,
}

/// What the per-mailbox attachment flag backfill did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkFlagBackfill {
    /// The mailbox was flagged; this many threads were updated.
    Flagged(u64),
    /// The mailbox has more threads than the caller allows one statement.
    TooManyThreads,
}
