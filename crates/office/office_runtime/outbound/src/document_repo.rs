//! [`OfficeDocumentRepoPort`] adapter wrapping [`documents_core::ports::DocumentRepo`].

use documents_core::content::{DocumentContent, DocumentContentLocation};
use documents_core::models::DocumentError;
use documents_core::ports::DocumentRepo;
use office_runtime_core::{OfficeDocumentRecord, OfficeDocumentRepoPort, OfficeRuntimeError};
use shared_types::document::{FileType, FileTypeExt};

/// Outbound [`OfficeDocumentRepoPort`] backed by any [`DocumentRepo`] implementation.
///
/// Supports user-, bot-, and team-owned documents cleanly and ignores soft-deleted rows.
#[derive(Clone)]
pub struct DocumentsCoreOfficeRepo<R> {
    repo: R,
}

impl<R> DocumentsCoreOfficeRepo<R> {
    /// Wraps `repo` as an [`OfficeDocumentRepoPort`].
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// Returns a reference to the underlying [`DocumentRepo`].
    pub fn inner(&self) -> &R {
        &self.repo
    }
}

impl<R: DocumentRepo> OfficeDocumentRepoPort for DocumentsCoreOfficeRepo<R> {
    #[tracing::instrument(
        name = "office_runtime.repo.get_document",
        skip_all,
        fields(document_id)
    )]
    async fn get_document(
        &self,
        document_id: &str,
    ) -> Result<Option<OfficeDocumentRecord>, OfficeRuntimeError> {
        let basic = match self.repo.get_basic_document(document_id).await {
            Ok(basic) => basic,
            Err(err) => {
                let anyhow_err: anyhow::Error = err.into();
                if is_not_found(&anyhow_err) {
                    return Ok(None);
                }
                let mapped = OfficeRuntimeError::Backend(format!(
                    "failed to load document metadata: {anyhow_err}"
                ));
                tracing::error!(error_kind = mapped.kind_str(), "document lookup failed");
                return Err(mapped);
            }
        };

        if basic.deleted_at.is_some() {
            return Ok(None);
        }

        let content = match self
            .repo
            .get_persisted_document_content(document_id)
            .await
            .map_err(|err| {
                let anyhow_err: anyhow::Error = err.into();
                OfficeRuntimeError::Backend(format!(
                    "failed to load document content metadata: {anyhow_err}"
                ))
            })? {
            Some(content) => content,
            None => {
                self.resolve_legacy_content(document_id, basic.try_file_type())
                    .await?
            }
        };

        Ok(Some(OfficeDocumentRecord {
            document_id: basic.document_id,
            owner: basic.owner,
            file_type: basic.file_type,
            content,
        }))
    }

    #[tracing::instrument(
        name = "office_runtime.repo.mark_synced",
        skip_all,
        fields(document_id)
    )]
    async fn mark_synced(&self, document_id: &str) -> Result<(), OfficeRuntimeError> {
        self.repo
            .set_document_content(
                document_id,
                DocumentContent::ready(DocumentContentLocation::SyncService),
            )
            .await
            .map_err(|err| {
                let anyhow_err: anyhow::Error = err.into();
                if is_not_found(&anyhow_err) {
                    OfficeRuntimeError::NotFound
                } else {
                    OfficeRuntimeError::Backend(format!(
                        "failed to mark document synced: {anyhow_err}"
                    ))
                }
            })
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to persist SyncService content location"
                );
            })
    }
}

impl<R: DocumentRepo> DocumentsCoreOfficeRepo<R> {
    async fn resolve_legacy_content(
        &self,
        document_id: &str,
        file_type: Option<FileType>,
    ) -> Result<DocumentContent, OfficeRuntimeError> {
        let version_result = if file_type.is_none_or(|ft| ft == FileType::Docx || ft.is_static()) {
            self.repo.get_document_version_id(document_id).await
        } else {
            self.repo.get_latest_document_version_id(document_id).await
        };

        match version_result {
            Ok((_, uploaded)) => Ok(DocumentContent::from_legacy_uploaded(uploaded, file_type)),
            Err(err) => {
                let anyhow_err: anyhow::Error = err.into();
                if is_not_found(&anyhow_err) {
                    Ok(DocumentContent::pending())
                } else {
                    Err(OfficeRuntimeError::Backend(format!(
                        "failed to resolve legacy upload status: {anyhow_err}"
                    )))
                }
            }
        }
    }
}

fn is_not_found(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| {
        cause
            .downcast_ref::<sqlx::Error>()
            .is_some_and(|sqlx_err| matches!(sqlx_err, sqlx::Error::RowNotFound))
            || cause
                .downcast_ref::<DocumentError>()
                .is_some_and(|doc_err| matches!(doc_err, DocumentError::NotFound(_)))
    })
}

#[cfg(test)]
mod test;
