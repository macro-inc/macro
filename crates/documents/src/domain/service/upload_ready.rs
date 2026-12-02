//! Mark a document ready as soon as its uploader confirms the bytes landed.

use super::*;
use crate::domain::ports::DocumentUploadReadyService;
use crate::domain::upload_finalize::{
    UploadReadyOutcome, upload_alone_makes_ready, upload_version,
};

impl<
    R: DocumentRepo,
    U: PresignedUploadUrlPort,
    T: TaskPropertiesPort,
    C: ConnectionService,
    Eam: EntityAccessManagementService,
    F: ForeignEntityService,
    B: MacroEventBroker,
    S: DocumentSyncPort,
> DocumentUploadReadyService for DocumentServiceImpl<R, U, T, C, Eam, F, B, S>
{
    /// The upload finalizer still runs on the same upload and finds the
    /// document ready; marking it ready twice writes the same row and
    /// publishes nothing.
    #[tracing::instrument(
        name = "document.upload_ready",
        err,
        skip(self),
        fields(document.upload_ready.outcome = tracing::field::Empty)
    )]
    async fn mark_upload_ready(
        &self,
        document_id: &str,
    ) -> Result<UploadReadyOutcome, DocumentError> {
        let outcome = self.upload_ready_outcome(document_id).await?;
        tracing::Span::current().record(
            "document.upload_ready.outcome",
            tracing::field::debug(outcome),
        );
        Ok(outcome)
    }
}

impl<
    R: DocumentRepo,
    U: PresignedUploadUrlPort,
    T: TaskPropertiesPort,
    C: ConnectionService,
    Eam: EntityAccessManagementService,
    F: ForeignEntityService,
    B: MacroEventBroker,
    S: DocumentSyncPort,
> DocumentServiceImpl<R, U, T, C, Eam, F, B, S>
{
    async fn upload_ready_outcome(
        &self,
        document_id: &str,
    ) -> Result<UploadReadyOutcome, DocumentError> {
        let document = self
            .repo
            .get_basic_document(document_id)
            .await
            .map_err(|error| map_basic_document_error(document_id, error.into()))?;
        let file_type = document.try_file_type();
        if !upload_alone_makes_ready(file_type) {
            return Ok(UploadReadyOutcome::LeftToFinalizer);
        }

        let persisted = self
            .repo
            .get_persisted_document_content(document_id)
            .await
            .map_err(|error| DocumentError::Internal(error.into()))?;
        let (version_id, uploaded) = upload_version(&self.repo, document_id, file_type).await?;
        let content =
            persisted.unwrap_or_else(|| DocumentContent::from_legacy_uploaded(uploaded, file_type));
        if content.state == DocumentContentState::Ready {
            return Ok(UploadReadyOutcome::AlreadyReady);
        }

        let key = build_cloud_storage_bucket_document_key(&document.owner, document_id, version_id);
        let stored = self
            .upload_url_service
            .document_object_exists(&key)
            .await
            .map_err(DocumentError::Internal)?;
        if !stored {
            return Ok(UploadReadyOutcome::NotUploaded);
        }

        self.repo
            .set_document_content(
                document_id,
                DocumentContent::ready(DocumentContentLocation::ObjectStorage),
            )
            .await
            .map_err(|error| DocumentError::Internal(error.into()))?;
        Ok(UploadReadyOutcome::Ready)
    }
}
