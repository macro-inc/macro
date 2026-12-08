//! The outbound adapters the document routes and tools read and write
//! through, as one type the host picks.

use crate::markdown_backfill::SyncServiceProbe;
use crate::ports::editing::EditingWorkerService;
use crate::ports::markdown::{MarkdownInitializationPort, SyncInitializeSnapshotPort};
use crate::ports::mentions::DocumentMentionTrackingPort;
use crate::text::LiveMarkdownReader;

/// The outbound adapters behind the document routes and tools. The host
/// builds one value holding the clients they go through.
pub trait DocumentAdapters: Clone + Send + Sync + 'static {
    /// Reads a markdown document's live body.
    type LexicalDocuments: LiveMarkdownReader;
    /// Probes and seeds sync-service documents.
    type SyncDocuments: SyncServiceProbe + SyncInitializeSnapshotPort;
    /// Writes the first snapshot of a new markdown document.
    type MarkdownInit: MarkdownInitializationPort + Clone;
    /// Stores the bytes of a new uploaded document.
    #[cfg(feature = "document_create")]
    type BytesUploader: crate::ports::create::DocumentBytesUploadPort + Clone + 'static;
    /// Stores the bytes of a new uploaded document.
    #[cfg(not(feature = "document_create"))]
    type BytesUploader: Clone + Send + Sync + 'static;
    /// Records the mentions a new document makes.
    type MentionTracker: DocumentMentionTrackingPort + Clone;
    /// The editing worker behind AI edits, canvases, spreadsheets and Word
    /// documents.
    type EditingWorker: EditingWorkerService;
    /// Reads the text comment marks anchor to.
    #[cfg(feature = "ai_tools")]
    type CommentMarks: crate::comments::CommentMarks;
    /// Reads the text comment marks anchor to.
    #[cfg(not(feature = "ai_tools"))]
    type CommentMarks: Send + Sync + 'static;

    /// The live markdown reader.
    fn lexical_documents(&self) -> Self::LexicalDocuments;

    /// The sync-service documents.
    fn sync_documents(&self) -> Self::SyncDocuments;

    /// The initializer that writes new markdown documents in the background.
    fn markdown_initializer(&self) -> Self::MarkdownInit;

    /// The initializer that writes a new markdown document's first snapshot
    /// and waits for it, so the document reads Ready only once sync-service
    /// holds its content.
    fn awaited_markdown_initializer(&self) -> Self::MarkdownInit;

    /// The uploader of new documents' bytes.
    fn bytes_uploader(&self) -> Self::BytesUploader;

    /// The reader of comment-mark text.
    fn comment_marks(&self) -> Self::CommentMarks;
}
