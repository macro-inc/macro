//! The document adapters over the lexical, sync and editing services.

use std::sync::Arc;

use documents_core::adapters::DocumentAdapters;
use lexical_client::LexicalClient;
use sync_service_client::SyncServiceClient;

use crate::clients::{LexicalDocuments, SyncServiceDocuments};
use crate::document_bytes_upload::ReqwestDocumentBytesUploader;
use crate::editing_worker_client::ReqwestEditingWorkerClient;
use crate::lexical_comment_marks::LexicalCommentMarks;
use crate::markdown_init::LexicalSyncMarkdownInitializer;
use crate::mention_tracker::LexicalCommsMentionTracker;

/// The production document adapters: the lexical and sync service clients
/// they all go through.
#[derive(Clone)]
pub struct ClientDocumentAdapters {
    lexical_client: Arc<LexicalClient>,
    sync_service_client: Arc<SyncServiceClient>,
}

impl ClientDocumentAdapters {
    /// Adapters over these clients.
    pub fn new(
        lexical_client: impl Into<Arc<LexicalClient>>,
        sync_service_client: impl Into<Arc<SyncServiceClient>>,
    ) -> Self {
        Self {
            lexical_client: lexical_client.into(),
            sync_service_client: sync_service_client.into(),
        }
    }
}

impl DocumentAdapters for ClientDocumentAdapters {
    type LexicalDocuments = LexicalDocuments;
    type SyncDocuments = SyncServiceDocuments;
    type MarkdownInit = LexicalSyncMarkdownInitializer;
    type BytesUploader = ReqwestDocumentBytesUploader;
    type MentionTracker = LexicalCommsMentionTracker;
    type EditingWorker = ReqwestEditingWorkerClient;
    type CommentMarks = LexicalCommentMarks;

    fn lexical_documents(&self) -> LexicalDocuments {
        LexicalDocuments::new(self.lexical_client.clone())
    }

    fn sync_documents(&self) -> SyncServiceDocuments {
        SyncServiceDocuments::new(self.sync_service_client.clone())
    }

    fn markdown_initializer(&self) -> LexicalSyncMarkdownInitializer {
        LexicalSyncMarkdownInitializer::detached(self.lexical_documents(), self.sync_documents())
    }

    fn awaited_markdown_initializer(&self) -> LexicalSyncMarkdownInitializer {
        LexicalSyncMarkdownInitializer::new(self.lexical_documents(), self.sync_documents())
    }

    fn bytes_uploader(&self) -> ReqwestDocumentBytesUploader {
        ReqwestDocumentBytesUploader::default()
    }

    fn comment_marks(&self) -> LexicalCommentMarks {
        LexicalCommentMarks::new(self.lexical_client.clone())
    }
}
