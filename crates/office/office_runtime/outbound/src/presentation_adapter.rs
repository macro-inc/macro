//! Adapts [`OfficeDocumentRuntime`] to `documents_core`'s object-safe
//! [`LivePresentationStore`] port, so presentation reads, renders and AI edits run against the
//! live `.pptx` room.

use std::sync::Arc;

use documents_core::permission_token::encode_receipt_permission_token;
use documents_core::ports::{
    BoxedPresentationFuture, LivePresentationEdit, LivePresentationError, LivePresentationStore,
};
use entity_access_core::models::{EditAccessLevel, EntityAccessReceipt, ViewAccessLevel};
use office_assets_core::AsyncAssetBlobStore;
use office_runtime_core::{
    LegacyArchiveStorePort, OfficeComputeExecutorPort, OfficeDocumentRepoPort,
    OfficeDocumentRuntime, OfficeFormat, OfficeRuntimeError, OfficeSyncRoomPort,
};
use permissions_types::share_permission::access_level::AccessLevel;
use pptx_engine::EditOp;
use pptx_engine::font::FontDb;

/// Wraps an [`OfficeDocumentRuntime`] to implement `documents_core`'s [`LivePresentationStore`]
/// without a core-to-core dependency from `documents_core` onto `office_runtime_core`.
pub struct OfficeRuntimePresentationAdapter<R, L, S, A, E> {
    runtime: Arc<OfficeDocumentRuntime<R, L, S, A, E>>,
    jwt_secret: Arc<str>,
}

impl<R, L, S, A, E> Clone for OfficeRuntimePresentationAdapter<R, L, S, A, E> {
    fn clone(&self) -> Self {
        Self {
            runtime: Arc::clone(&self.runtime),
            jwt_secret: Arc::clone(&self.jwt_secret),
        }
    }
}

impl<R, L, S, A, E> OfficeRuntimePresentationAdapter<R, L, S, A, E> {
    /// Creates an adapter around `runtime`; edits are written to the room with document
    /// permission tokens signed with `jwt_secret`.
    pub fn new(runtime: Arc<OfficeDocumentRuntime<R, L, S, A, E>>, jwt_secret: &str) -> Self {
        Self {
            runtime,
            jwt_secret: Arc::from(jwt_secret),
        }
    }
}

impl<R, L, S, A, E> LivePresentationStore for OfficeRuntimePresentationAdapter<R, L, S, A, E>
where
    R: OfficeDocumentRepoPort + 'static,
    L: LegacyArchiveStorePort + 'static,
    S: OfficeSyncRoomPort + 'static,
    A: AsyncAssetBlobStore + 'static,
    E: OfficeComputeExecutorPort + 'static,
{
    fn export_pptx<'a>(
        &'a self,
        access: &'a EntityAccessReceipt<ViewAccessLevel>,
    ) -> BoxedPresentationFuture<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            let document_id = &access.entity().entity_id;
            // No room yet: the caller reads the immutable upload without creating one.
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
                Ok(exported) if exported.format == OfficeFormat::Slides => Ok(Some(exported.bytes)),
                Ok(_)
                | Err(OfficeRuntimeError::UnsupportedFileType | OfficeRuntimeError::NotFound) => {
                    Ok(None)
                }
                Err(err) => Err(anyhow::Error::new(err)),
            }
        })
    }

    fn edit<'a>(
        &'a self,
        access: &'a EntityAccessReceipt<EditAccessLevel>,
        ops: Vec<EditOp>,
    ) -> BoxedPresentationFuture<'a, LivePresentationEdit> {
        Box::pin(async move {
            let token =
                encode_receipt_permission_token(access, AccessLevel::Edit, &self.jwt_secret)
                    .map_err(|err| anyhow::anyhow!("minting the room token: {err}"))?;
            let ops = Arc::new(ops);
            let applied = self
                .runtime
                .apply_presentation_edit(access, &token, move |presentation| {
                    presentation
                        .apply(&ops, FontDb::global())
                        .map_err(|err| OfficeRuntimeError::InvalidRequest(err.to_string()))
                })
                .await
                .map_err(edit_error)?;
            Ok(LivePresentationEdit {
                presentation: applied.presentation,
                result: applied.value,
            })
        })
    }
}

/// Runtime failures the caller can act on become [`LivePresentationError`]; the rest stay
/// infrastructure errors.
fn edit_error(err: OfficeRuntimeError) -> anyhow::Error {
    let rejected =
        |message: &str| anyhow::Error::new(LivePresentationError::Rejected(message.to_owned()));
    match err {
        OfficeRuntimeError::InvalidRequest(message) => {
            anyhow::Error::new(LivePresentationError::Rejected(message))
        }
        OfficeRuntimeError::ConflictBusy => anyhow::Error::new(LivePresentationError::Busy),
        OfficeRuntimeError::LegacyArchivePending => {
            rejected("this presentation is still being processed — try again in a moment")
        }
        OfficeRuntimeError::LegacyArchiveMissing => {
            rejected("the original PowerPoint file is no longer available")
        }
        OfficeRuntimeError::LegacyArchiveFailed(_) => {
            rejected("this presentation failed processing and cannot be edited")
        }
        OfficeRuntimeError::UnsupportedFileType => {
            rejected("the document is not a PowerPoint (.pptx) presentation")
        }
        other => anyhow::Error::new(other),
    }
}

#[cfg(test)]
mod test;
