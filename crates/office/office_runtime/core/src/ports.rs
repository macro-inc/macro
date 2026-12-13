//! Pure async outbound ports required by [`crate::OfficeDocumentRuntime`].

use std::fmt;
use std::future::Future;

use documents_core::content::DocumentContent;
use macro_sync_service_jwt::DocumentPermissionToken;
use model_owner::Owner;

use crate::error::OfficeRuntimeError;
use crate::format::OfficeFormat;

/// Document metadata loaded by [`OfficeDocumentRepoPort::get_document`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfficeDocumentRecord {
    /// Canonical Macro document identifier.
    pub document_id: String,
    /// Owning principal (`User`, `Bot`, or `Team`).
    pub owner: Owner,
    /// Stored file type string (for example `"docx"`, `"pptx"`, `"xlsx"`, or `"xlsm"`).
    pub file_type: Option<String>,
    /// Current content lifecycle state and canonical location.
    pub content: DocumentContent,
}

/// Persistence port for loading Office document metadata and marking lazy upgrade completion.
pub trait OfficeDocumentRepoPort: Send + Sync {
    /// Loads basic metadata and content location for `document_id`, returning `None` when
    /// missing or soft-deleted.
    fn get_document(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<OfficeDocumentRecord>, OfficeRuntimeError>> + Send;

    /// Persists `DocumentContent::ready(DocumentContentLocation::SyncService)` for `document_id`
    /// while leaving `document_id`, URLs, ACLs, mentions, and immutable v0 archives intact.
    fn mark_synced(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<(), OfficeRuntimeError>> + Send;
}

/// Result of reading a document's immutable v0 legacy archive.
#[derive(Clone, PartialEq, Eq)]
pub enum LegacyArchiveBytes {
    /// Complete v0 Office package bytes ready for one-time import into Loro.
    Ready(Vec<u8>),
    /// Upload or BOM extraction is still in progress; callers should retry shortly.
    Pending,
    /// No legacy v0 archive bytes exist for this document.
    Missing,
}

impl fmt::Debug for LegacyArchiveBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ready(bytes) => f
                .debug_struct("LegacyArchiveBytes::Ready")
                .field("byte_len", &bytes.len())
                .finish(),
            Self::Pending => f.write_str("LegacyArchiveBytes::Pending"),
            Self::Missing => f.write_str("LegacyArchiveBytes::Missing"),
        }
    }
}

/// Strictly read-only port for fetching immutable v0 legacy Office archives.
///
/// This trait intentionally exposes no write or delete methods so the runtime can never
/// overwrite or destroy the original S3 v0 archive during or after lazy upgrade.
pub trait LegacyArchiveStorePort: Send + Sync {
    /// Reads the immutable v0 Office package bytes for `record`.
    fn read_legacy_archive(
        &self,
        record: &OfficeDocumentRecord,
        format: OfficeFormat,
    ) -> impl Future<Output = Result<LegacyArchiveBytes, OfficeRuntimeError>> + Send;
}

/// Outcome of initializing a collaborative Loro room from an initial snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitRoomOutcome {
    /// A brand-new room was created from the supplied snapshot.
    Initialized,
    /// Another writer initialized the room concurrently (HTTP 409); existing state is kept.
    AlreadyExists,
}

/// Stateless current Loro room snapshot returned by [`OfficeSyncRoomPort::read_current_state`].
#[derive(Clone, PartialEq, Eq)]
pub struct RoomSnapshot {
    /// Encoded Loro state bytes (`ExportMode::StateOnly`).
    pub snapshot: Vec<u8>,
    /// Opaque room version identifier reported by `sync_service` (`x-document-version`).
    pub version: Option<String>,
}

impl fmt::Debug for RoomSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RoomSnapshot")
            .field("snapshot_len", &self.snapshot.len())
            .field("version", &self.version)
            .finish()
    }
}

/// Signed editable room state paired with its compare-and-swap revision token.
#[derive(Clone, PartialEq, Eq)]
pub struct SignedRoomState {
    /// Editable (typically shallow) Loro snapshot bytes.
    pub snapshot: Vec<u8>,
    /// Encoded Loro version vector used as `expectedRevision` on subsequent updates.
    pub revision: Vec<u8>,
}

impl fmt::Debug for SignedRoomState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignedRoomState")
            .field("snapshot_len", &self.snapshot.len())
            .field("revision_len", &self.revision.len())
            .finish()
    }
}

/// Outcome of an optimistic-concurrency signed Loro update.
#[derive(Clone, PartialEq, Eq)]
pub enum RoomUpdateOutcome {
    /// The update was applied (or already present); `revision` is the room's new version vector.
    Applied {
        /// Encoded Loro version vector after the update.
        revision: Vec<u8>,
    },
    /// Another writer advanced the room past `expected_revision` (HTTP 409); caller must retry.
    Conflict,
}

impl fmt::Debug for RoomUpdateOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Applied { revision } => f
                .debug_struct("RoomUpdateOutcome::Applied")
                .field("revision_len", &revision.len())
                .finish(),
            Self::Conflict => f.write_str("RoomUpdateOutcome::Conflict"),
        }
    }
}

/// Generic, format-agnostic CRDT room port backed by Layer 1 (`sync_service`).
pub trait OfficeSyncRoomPort: Send + Sync {
    /// Returns `true` when `document_id` already has an initialized collaborative room.
    fn room_exists(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<bool, OfficeRuntimeError>> + Send;

    /// Returns the opaque current room version identifier when `document_id` has an
    /// initialized collaborative room, enabling fast-path export cache checks without
    /// downloading the snapshot.
    fn room_version(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<String>, OfficeRuntimeError>> + Send;

    /// Initializes `document_id`'s collaborative room with `snapshot` if it does not yet exist.
    fn initialize_room(
        &self,
        document_id: &str,
        snapshot: Vec<u8>,
    ) -> impl Future<Output = Result<InitRoomOutcome, OfficeRuntimeError>> + Send;

    /// Reads the stateless current Loro state (`ExportMode::StateOnly`) for server reads.
    fn read_current_state(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<RoomSnapshot>, OfficeRuntimeError>> + Send;

    /// Reads editable Loro state and its CAS `revision` using a scoped permission JWT.
    fn read_signed_state(
        &self,
        document_id: &str,
        token: &DocumentPermissionToken,
    ) -> impl Future<Output = Result<SignedRoomState, OfficeRuntimeError>> + Send;

    /// Applies an incremental Loro `update` guarded by `expected_revision` and a scoped JWT.
    fn apply_signed_update(
        &self,
        document_id: &str,
        token: &DocumentPermissionToken,
        expected_revision: Vec<u8>,
        update: Vec<u8>,
    ) -> impl Future<Output = Result<RoomUpdateOutcome, OfficeRuntimeError>> + Send;

    /// Reads editable Loro state and its CAS `revision` for a server-side in-place schema
    /// migration (for example migrating legacy `.docx` v1/v2 `b64:` rooms to v3 + `opcAssets`).
    fn read_migration_state(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<SignedRoomState, OfficeRuntimeError>> + Send;

    /// Applies an idempotent server-side in-place migration Loro `update` guarded by
    /// `expected_revision`.
    fn apply_migration_update(
        &self,
        document_id: &str,
        expected_revision: Vec<u8>,
        update: Vec<u8>,
    ) -> impl Future<Output = Result<RoomUpdateOutcome, OfficeRuntimeError>> + Send;
}

/// Execution port for running CPU-intensive synchronous Office engine operations (`import`,
/// `export`, `project`, `apply_edit`) without blocking async runtime worker threads.
pub trait OfficeComputeExecutorPort: Send + Sync {
    /// Executes the synchronous CPU-bound `work` closure and returns its result.
    ///
    /// Production adapters offload onto `tokio::task::spawn_blocking` guarded by a bounded
    /// concurrency semaphore; pure unit tests may execute inline via [`InlineComputeExecutor`].
    fn run_blocking<T, F>(
        &self,
        work: F,
    ) -> impl Future<Output = Result<T, OfficeRuntimeError>> + Send
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, OfficeRuntimeError> + Send + 'static;
}

/// Zero-dependency inline [`OfficeComputeExecutorPort`] for pure unit tests and non-Tokio callers.
#[derive(Clone, Copy, Debug, Default)]
pub struct InlineComputeExecutor;

impl OfficeComputeExecutorPort for InlineComputeExecutor {
    async fn run_blocking<T, F>(&self, work: F) -> Result<T, OfficeRuntimeError>
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, OfficeRuntimeError> + Send + 'static,
    {
        work()
    }
}
