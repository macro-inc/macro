//! Production Turso storage adapter for the normalized GraphQL cache.
//!
//! The adapter implements every [`cache_core::store::Storage`] operation with
//! the frozen compound-key schema, checked postcard payloads, strict-head
//! mutation leasing, and immediate write transactions. A database written at an
//! older storage version with registered upgrade steps is upgraded in place;
//! other incompatible or uncertain disposable state is classified for physical
//! reset, never copied, logged, or redirected to a fallback backend. Only its
//! mutation queue is carried to the next database, which no refetch replaces.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

mod driver;
mod error;
mod key;
pub mod query_telemetry;
pub mod sql;
mod storage;

pub use driver::{WalCheckpoint, WalPosition};
pub use error::{PhysicalResetReason, TursoStorageError};
pub use storage::{
    AttachmentFactsStep, QueueImport, QueueLoss, QueueRead, QueuedMutationCount,
    STORAGE_SCHEMA_VERSION, SalvageFile, SalvagedQueue, SchemaAdoption, TursoStorage,
    TursoStorageCloseOutcome, TursoStorageOpenOutcome, Unrecorded,
};

#[cfg(feature = "migration-test-hooks")]
pub use storage::migration_test_hooks;

#[cfg(target_arch = "wasm32")]
pub use storage::{
    HealthyTursoStorageClosed, ResetRequiredTursoStorageClosed, TursoStorageCloseFailure,
    TursoStorageOpenFailure, TursoStorageResetFailure, count_queued_mutations, read_queue,
};
#[cfg(not(target_arch = "wasm32"))]
pub use storage::{TursoFileDatabase, TursoMemoryDatabase};
