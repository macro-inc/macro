//! Adapts [`OfficeDocumentRuntime`] to `documents_core`'s narrow object-safe Word ports
//! ([`LiveWordReader`] and [`WordDocumentUpgrader`]).

use std::sync::Arc;

use documents_core::ports::{
    BoxedWordFuture, LiveWordReader, WordDocumentRejected, WordDocumentUpgrader,
};
use entity_access_core::models::{EntityAccessReceipt, ViewAccessLevel};
use office_assets_core::AsyncAssetBlobStore;
use office_runtime_core::{
    LegacyArchiveStorePort, OfficeComputeExecutorPort, OfficeDocumentRepoPort,
    OfficeDocumentRuntime, OfficeFormat, OfficeProjection, OfficeRuntimeError, OfficeSyncRoomPort,
};

/// Wraps an [`OfficeDocumentRuntime`] to implement `documents_core`'s [`LiveWordReader`] and
/// [`WordDocumentUpgrader`] ports without introducing a core-to-core dependency from
/// `documents_core` onto `office_runtime_core`.
pub struct OfficeRuntimeWordAdapter<R, L, S, A, E> {
    runtime: Arc<OfficeDocumentRuntime<R, L, S, A, E>>,
}

impl<R, L, S, A, E> Clone for OfficeRuntimeWordAdapter<R, L, S, A, E> {
    fn clone(&self) -> Self {
        Self {
            runtime: Arc::clone(&self.runtime),
        }
    }
}

impl<R, L, S, A, E> OfficeRuntimeWordAdapter<R, L, S, A, E> {
    /// Creates an adapter around `runtime`.
    pub fn new(runtime: Arc<OfficeDocumentRuntime<R, L, S, A, E>>) -> Self {
        Self { runtime }
    }
}

impl<R, L, S, A, E> LiveWordReader for OfficeRuntimeWordAdapter<R, L, S, A, E>
where
    R: OfficeDocumentRepoPort + 'static,
    L: LegacyArchiveStorePort + 'static,
    S: OfficeSyncRoomPort + 'static,
    A: AsyncAssetBlobStore + 'static,
    E: OfficeComputeExecutorPort + 'static,
{
    fn plain_text<'a>(
        &'a self,
        access: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> BoxedWordFuture<'a, Option<String>> {
        Box::pin(async move {
            let document_id = &access.entity().entity_id;
            if !self
                .runtime
                .sync()
                .room_exists(document_id)
                .await
                .map_err(anyhow::Error::new)?
            {
                return Ok(None);
            }
            match self.runtime.project_office_document(access).await {
                Ok(projected) => match projected.projection {
                    OfficeProjection::Word(word) => Ok(Some(word.plain_text())),
                    _ => Ok(None),
                },
                Err(OfficeRuntimeError::UnsupportedFileType | OfficeRuntimeError::NotFound) => {
                    Ok(None)
                }
                Err(err) => Err(anyhow::Error::new(err)),
            }
        })
    }

    fn export_docx<'a>(
        &'a self,
        access: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> BoxedWordFuture<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            let document_id = &access.entity().entity_id;
            if !self
                .runtime
                .sync()
                .room_exists(document_id)
                .await
                .map_err(anyhow::Error::new)?
            {
                return Ok(None);
            }
            match self.runtime.export_office_file(access).await {
                Ok(exported) if exported.format == OfficeFormat::Word => Ok(Some(exported.bytes)),
                Ok(_)
                | Err(OfficeRuntimeError::UnsupportedFileType | OfficeRuntimeError::NotFound) => {
                    Ok(None)
                }
                Err(err) => Err(anyhow::Error::new(err)),
            }
        })
    }
}

impl<R, L, S, A, E> WordDocumentUpgrader for OfficeRuntimeWordAdapter<R, L, S, A, E>
where
    R: OfficeDocumentRepoPort + 'static,
    L: LegacyArchiveStorePort + 'static,
    S: OfficeSyncRoomPort + 'static,
    A: AsyncAssetBlobStore + 'static,
    E: OfficeComputeExecutorPort + 'static,
{
    fn ensure_upgraded<'a>(
        &'a self,
        access: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> BoxedWordFuture<'a, ()> {
        Box::pin(async move {
            match self.runtime.ensure_upgraded(access).await {
                Ok(_) => Ok(()),
                Err(
                    OfficeRuntimeError::LegacyArchivePending | OfficeRuntimeError::ConflictBusy,
                ) => Err(anyhow::Error::new(WordDocumentRejected(
                    "this Word document is still being processed — try again in a moment"
                        .to_owned(),
                ))),
                Err(OfficeRuntimeError::LegacyArchiveMissing) => {
                    Err(anyhow::Error::new(WordDocumentRejected(
                        "the original Word file is no longer available".to_owned(),
                    )))
                }
                Err(OfficeRuntimeError::UnsupportedFileType) => {
                    Err(anyhow::Error::new(WordDocumentRejected(
                        "this tool works on Word (.docx) documents only".to_owned(),
                    )))
                }
                Err(OfficeRuntimeError::LegacyArchiveFailed(_)) => {
                    Err(anyhow::Error::new(WordDocumentRejected(
                        "this Word document failed processing and cannot be opened".to_owned(),
                    )))
                }
                Err(err) => Err(anyhow::Error::new(err)),
            }
        })
    }
}
