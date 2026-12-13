//! Reading and editing uploaded Word (`.docx`) documents for AI tools.
//!
//! A DOCX has a live collaborative copy in the sync service; the editing
//! worker reads and edits that copy, so people with the document open see an
//! agent's edits as they land. Before invoking the editing worker, this service
//! delegates lazy upgrade/migration to `office_runtime` through [`WordDocumentUpgrader`].

mod models;
pub use models::*;

use super::{
    permission_token::encode_permission_token,
    ports::{DocumentService, editing::EditingWorkerService},
};
use entity_access_core::models::{EditAccessLevel, EntityAccessReceipt, ViewAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::access_level::AccessLevel;
use std::sync::Arc;

/// Most operations one edit may apply.
pub const MAX_OPERATIONS: usize = 50;

/// Longest author name an edit may record.
pub const MAX_AUTHOR_LENGTH: usize = 100;

/// Narrow document metadata capability the Word document workflows need.
#[cfg_attr(test, mockall::automock)]
pub trait WordDocumentLookup: Send + Sync + 'static {
    /// The document's file type, as stored.
    fn file_type(
        &self,
        document_id: &str,
    ) -> impl std::future::Future<Output = anyhow::Result<Option<String>>> + Send;

    /// The name a user goes by, when they set one.
    fn display_name(
        &self,
        user_id: &str,
    ) -> impl std::future::Future<Output = anyhow::Result<Option<String>>> + Send;
}

impl<D: DocumentService> WordDocumentLookup for D {
    async fn file_type(&self, document_id: &str) -> anyhow::Result<Option<String>> {
        Ok(self
            .internal_get_basic_document(document_id)
            .await?
            .file_type)
    }

    async fn display_name(&self, user_id: &str) -> anyhow::Result<Option<String>> {
        Ok(self.internal_get_user_display_name(user_id).await?)
    }
}

pub use crate::ports::{WordDocumentRejected, WordDocumentUpgrader};

/// Used where no `office_runtime` upgrader is wired: upgrading fails with a clear message.
pub struct NoWordDocumentUpgrader;

impl WordDocumentUpgrader for NoWordDocumentUpgrader {
    fn ensure_upgraded<'a>(
        &'a self,
        _access: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = anyhow::Result<()>> + Send + 'a>> {
        Box::pin(async {
            anyhow::bail!("Word documents nobody has opened yet cannot be prepared from this host")
        })
    }
}

/// Runs Word document workflows after the caller obtains the required receipt.
pub struct WordDocumentService<D, W> {
    documents: Arc<D>,
    worker: Arc<W>,
    upgrader: Arc<dyn WordDocumentUpgrader>,
    token_secret: String,
}

impl<D, W> WordDocumentService<D, W>
where
    D: WordDocumentLookup,
    W: EditingWorkerService,
{
    /// Compose the domain service from document, execution, and `office_runtime` upgrader ports.
    pub fn new(
        documents: Arc<D>,
        worker: Arc<W>,
        upgrader: Arc<dyn WordDocumentUpgrader>,
        token_secret: String,
    ) -> Self {
        Self {
            documents,
            worker,
            upgrader,
            token_secret,
        }
    }

    /// Describe the live document with its paragraph and table ids.
    pub async fn read(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        user: &MacroUserIdStr<'_>,
        actor: Option<&str>,
        start: Option<u32>,
        count: Option<u32>,
    ) -> anyhow::Result<WordDocumentResponse> {
        self.run(
            receipt,
            user,
            actor,
            AccessLevel::View,
            WordDocumentRequest::Read { start, count },
        )
        .await
    }

    /// Apply an atomic batch of edits to the live document. Tracked changes
    /// and comments are attributed to `options.author`, else to the
    /// requesting user (never to the agent): they are the user's redline.
    pub async fn edit(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        user: &MacroUserIdStr<'_>,
        actor: Option<&str>,
        operations: Vec<WordDocumentOperation>,
        options: WordEditOptions,
    ) -> anyhow::Result<WordDocumentResponse> {
        if operations.is_empty() || operations.len() > MAX_OPERATIONS {
            return Err(WordDocumentRejected(format!(
                "Send between 1 and {MAX_OPERATIONS} operations."
            ))
            .into());
        }
        let author = match options.author.as_deref().map(str::trim) {
            Some(name) if !name.is_empty() => {
                if name.chars().count() > MAX_AUTHOR_LENGTH || name.contains(['\n', '\r']) {
                    return Err(WordDocumentRejected(format!(
                        "author must be one line of at most {MAX_AUTHOR_LENGTH} characters."
                    ))
                    .into());
                }
                name.to_owned()
            }
            _ => self.user_name(user).await,
        };
        let view_receipt = receipt
            .try_into_requirement::<ViewAccessLevel>()
            .map_err(|e| anyhow::anyhow!("edit receipt must satisfy view access: {e}"))?;
        self.run(
            view_receipt,
            user,
            actor,
            AccessLevel::Edit,
            WordDocumentRequest::Edit {
                operations,
                track_changes: options.track_changes,
                author,
            },
        )
        .await
    }

    /// The requesting user's name as Word should show it: the name they set,
    /// else their email's local part.
    async fn user_name(&self, user: &MacroUserIdStr<'_>) -> String {
        match self.documents.display_name(user.as_ref()).await {
            Ok(Some(name)) => name.chars().take(MAX_AUTHOR_LENGTH).collect(),
            Ok(None) => email_name(user),
            Err(error) => {
                tracing::warn!(error = ?error, "could not look up the user's name");
                email_name(user)
            }
        }
    }

    async fn run(
        &self,
        view_receipt: EntityAccessReceipt<ViewAccessLevel>,
        user: &MacroUserIdStr<'_>,
        actor: Option<&str>,
        access: AccessLevel,
        request: WordDocumentRequest,
    ) -> anyhow::Result<WordDocumentResponse> {
        let document_id = view_receipt.entity().entity_id.clone();
        let file_type = self.documents.file_type(&document_id).await?;
        if file_type.as_deref() != Some("docx") {
            return Err(WordDocumentRejected(
                "This works on uploaded Word (.docx) documents only. Use EditDocument for Macro markdown documents and ReadContent for other files.".to_owned(),
            )
            .into());
        }
        let token = encode_permission_token(
            Some(user.to_string()),
            document_id.clone(),
            access,
            &self.token_secret,
            actor.map(str::to_owned),
        )?;
        self.ensure_live_copy(&view_receipt).await?;
        self.worker
            .word_document(&document_id, &token, &request)
            .await
    }

    /// Delegate lazy upgrade/migration to `office_runtime` through [`WordDocumentUpgrader`].
    #[tracing::instrument(
        name = "word_document.ensure_live_copy",
        skip_all,
        fields(document_id = %access.entity().entity_id),
        err
    )]
    async fn ensure_live_copy(
        &self,
        access: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> anyhow::Result<()> {
        self.upgrader.ensure_upgraded(access).await
    }
}

fn email_name(user: &MacroUserIdStr<'_>) -> String {
    let email = user.email_str();
    email.split('@').next().unwrap_or(email).to_owned()
}

#[cfg(test)]
mod test;
