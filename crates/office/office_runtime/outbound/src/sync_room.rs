//! [`OfficeSyncRoomPort`] adapter backed by [`SyncServiceClient`].

use documents_core::permission_token::encode_permission_token;
use macro_sync_service_jwt::DocumentPermissionToken;
use office_runtime_core::{
    InitRoomOutcome, OfficeRuntimeError, OfficeSyncRoomPort, RoomSnapshot, RoomUpdateOutcome,
    SignedRoomState,
};
use permissions_types::share_permission::access_level::AccessLevel;
use sync_service_client::SyncServiceClient;
use sync_service_client::document_state::{DocumentStateError, DocumentUpdate};
use sync_service_client::initialize::SnapshotAlreadyExists;

/// Outbound [`OfficeSyncRoomPort`] delegating room existence, initialization, stateless reads,
/// and optimistic-concurrency signed updates to [`SyncServiceClient`].
#[derive(Clone)]
pub struct SyncServiceOfficeRoom {
    client: SyncServiceClient,
    migration_jwt_secret: Option<String>,
}

impl SyncServiceOfficeRoom {
    /// Wraps `client` as an [`OfficeSyncRoomPort`] without internal migration token minting.
    pub fn new(client: SyncServiceClient) -> Self {
        Self {
            client,
            migration_jwt_secret: None,
        }
    }

    /// Wraps `client` as an [`OfficeSyncRoomPort`] with `migration_jwt_secret` enabled for
    /// server-side in-place legacy room schema migrations.
    pub fn with_migration_jwt_secret(
        client: SyncServiceClient,
        migration_jwt_secret: String,
    ) -> Self {
        Self {
            client,
            migration_jwt_secret: Some(migration_jwt_secret),
        }
    }

    /// Returns a reference to the underlying [`SyncServiceClient`].
    pub fn client(&self) -> &SyncServiceClient {
        &self.client
    }

    fn mint_migration_token(
        &self,
        document_id: &str,
    ) -> Result<DocumentPermissionToken, OfficeRuntimeError> {
        let Some(secret) = self.migration_jwt_secret.as_deref() else {
            return Err(OfficeRuntimeError::Backend(
                "migration JWT secret is not configured on SyncServiceOfficeRoom".to_owned(),
            ));
        };
        encode_permission_token(
            None,
            document_id.to_owned(),
            AccessLevel::Edit,
            secret,
            None,
        )
        .map_err(|err| {
            OfficeRuntimeError::Backend(format!("failed to mint migration permission token: {err}"))
        })
    }
}

impl OfficeSyncRoomPort for SyncServiceOfficeRoom {
    #[tracing::instrument(name = "office_runtime.sync.exists", skip_all, fields(document_id))]
    async fn room_exists(&self, document_id: &str) -> Result<bool, OfficeRuntimeError> {
        self.client
            .exists(document_id)
            .await
            .map_err(|err| {
                OfficeRuntimeError::Backend(format!("sync service exists check failed: {err}"))
            })
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to check sync room existence"
                );
            })
    }

    #[tracing::instrument(name = "office_runtime.sync.version", skip_all, fields(document_id))]
    async fn room_version(&self, document_id: &str) -> Result<Option<String>, OfficeRuntimeError> {
        self.client
            .version(document_id)
            .await
            .map_err(map_document_state_error)
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to read sync room version"
                );
            })
    }

    #[tracing::instrument(
        name = "office_runtime.sync.initialize_room",
        skip_all,
        fields(document_id, snapshot_len = snapshot.len())
    )]
    async fn initialize_room(
        &self,
        document_id: &str,
        snapshot: Vec<u8>,
    ) -> Result<InitRoomOutcome, OfficeRuntimeError> {
        match self
            .client
            .initialize_from_snapshot(document_id, &snapshot)
            .await
        {
            Ok(()) => Ok(InitRoomOutcome::Initialized),
            Err(err) if err.downcast_ref::<SnapshotAlreadyExists>().is_some() => {
                Ok(InitRoomOutcome::AlreadyExists)
            }
            Err(err) => {
                let mapped = OfficeRuntimeError::Backend(format!(
                    "sync service room initialization failed: {err}"
                ));
                tracing::error!(
                    error_kind = mapped.kind_str(),
                    "failed to initialize sync room from snapshot"
                );
                Err(mapped)
            }
        }
    }

    #[tracing::instrument(
        name = "office_runtime.sync.read_current_state",
        skip_all,
        fields(document_id)
    )]
    async fn read_current_state(
        &self,
        document_id: &str,
    ) -> Result<Option<RoomSnapshot>, OfficeRuntimeError> {
        let state = self
            .client
            .current_state(document_id)
            .await
            .map_err(map_document_state_error)
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to read stateless current room state"
                );
            })?;

        Ok(state.map(|current| RoomSnapshot {
            snapshot: current.snapshot,
            version: current.version,
        }))
    }

    #[tracing::instrument(
        name = "office_runtime.sync.read_signed_state",
        skip_all,
        fields(document_id)
    )]
    async fn read_signed_state(
        &self,
        document_id: &str,
        token: &DocumentPermissionToken,
    ) -> Result<SignedRoomState, OfficeRuntimeError> {
        let state = self
            .client
            .document_state(document_id, token)
            .await
            .map_err(map_document_state_error)
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to read signed editable room state"
                );
            })?;

        Ok(SignedRoomState {
            snapshot: state.snapshot,
            revision: state.revision,
        })
    }

    #[tracing::instrument(
        name = "office_runtime.sync.apply_signed_update",
        skip_all,
        fields(document_id, update_len = update.len())
    )]
    async fn apply_signed_update(
        &self,
        document_id: &str,
        token: &DocumentPermissionToken,
        expected_revision: Vec<u8>,
        update: Vec<u8>,
    ) -> Result<RoomUpdateOutcome, OfficeRuntimeError> {
        let outcome = self
            .client
            .update_document(document_id, token, &expected_revision, &update)
            .await
            .map_err(map_document_state_error)
            .inspect_err(|err| {
                tracing::error!(
                    error_kind = err.kind_str(),
                    "failed to apply signed update to sync room"
                );
            })?;

        Ok(match outcome {
            DocumentUpdate::Applied { revision } => RoomUpdateOutcome::Applied { revision },
            DocumentUpdate::Conflict => RoomUpdateOutcome::Conflict,
        })
    }

    async fn read_migration_state(
        &self,
        document_id: &str,
    ) -> Result<SignedRoomState, OfficeRuntimeError> {
        let token = self.mint_migration_token(document_id)?;
        self.read_signed_state(document_id, &token).await
    }

    async fn apply_migration_update(
        &self,
        document_id: &str,
        expected_revision: Vec<u8>,
        update: Vec<u8>,
    ) -> Result<RoomUpdateOutcome, OfficeRuntimeError> {
        let token = self.mint_migration_token(document_id)?;
        self.apply_signed_update(document_id, &token, expected_revision, update)
            .await
    }
}

fn map_document_state_error(err: DocumentStateError) -> OfficeRuntimeError {
    match err {
        DocumentStateError::Unauthorized | DocumentStateError::Forbidden => {
            OfficeRuntimeError::Unauthorized
        }
        DocumentStateError::NotFound => OfficeRuntimeError::NotFound,
        DocumentStateError::TooLarge => OfficeRuntimeError::RoomStateTooLarge,
        DocumentStateError::Invalid | DocumentStateError::InvalidResponse(_) => {
            OfficeRuntimeError::InvalidRoomState(err.to_string())
        }
        DocumentStateError::Transport(_) | DocumentStateError::Rejected(_) => {
            OfficeRuntimeError::Backend(err.to_string())
        }
    }
}

#[cfg(test)]
mod test;
