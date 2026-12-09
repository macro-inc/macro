//! What the artifact service needs from the outside.

use std::future::Future;

use entity_basic_types::DocumentBasic;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::CreationPrincipal;

use crate::error::ArtifactError;
use crate::models::{ArtifactVersion, VersionNumber, VersionSummary};

/// The saved versions of artifacts.
pub trait ArtifactVersions: Send + Sync + 'static {
    /// The highest version number of `document_id`, or `None` before its
    /// first save.
    fn current_number(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<VersionNumber>, ArtifactError>> + Send;

    /// Version `number` of `document_id`.
    fn version(
        &self,
        document_id: &str,
        number: VersionNumber,
    ) -> impl Future<Output = Result<Option<ArtifactVersion>, ArtifactError>> + Send;

    /// Every version of `document_id`, newest first.
    fn summaries(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Vec<VersionSummary>, ArtifactError>> + Send;

    /// Save `version` when `version.number - 1` is the current number (0
    /// before the first save). Returns false, storing nothing, when another
    /// save got there first.
    fn insert_next(
        &self,
        version: &ArtifactVersion,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;
}

/// The bytes of artifact files, stored once per artifact under their hash.
pub trait ArtifactObjects: Send + Sync + 'static {
    /// Store `bytes` as `sha256` for `document_id`. Storing the same content
    /// again is harmless.
    fn put(
        &self,
        document_id: &str,
        sha256: &str,
        content_type: &str,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// The bytes stored as `sha256` for `document_id`.
    fn get(
        &self,
        document_id: &str,
        sha256: &str,
    ) -> impl Future<Output = Result<bytes::Bytes, ArtifactError>> + Send;
}

/// The document an artifact is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactDocument {
    /// Its id.
    pub document_id: String,
    /// Its name.
    pub name: String,
}

/// The documents domain, for an artifact's document.
pub trait ArtifactDocuments: Send + Sync + 'static {
    /// Create an artifact document for `principal`, with link sharing off
    /// whatever the team's default, recording its creation as every created
    /// document records it.
    fn create(
        &self,
        principal: &CreationPrincipal,
        name: &str,
        project_id: Option<uuid::Uuid>,
    ) -> impl Future<Output = Result<ArtifactDocument, ArtifactError>> + Send;

    /// Remove a document whose first version could not be saved, so a failed
    /// create leaves nothing behind.
    fn discard(&self, document_id: &str) -> impl Future<Output = ()> + Send;

    /// The artifact document `document_id`, or `None` when it does not exist
    /// or is another kind of document.
    fn get(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<ArtifactDocument>, ArtifactError>> + Send;
}

/// Whether artifacts are turned on for a person (the `enable-artifacts`
/// flag). Never an access check: who may open or change an artifact is its
/// document's sharing.
pub trait ArtifactsRollout: Send + Sync + 'static {
    /// Whether `user_id` may create and save artifacts.
    fn enabled_for(&self, user_id: &MacroUserIdStr<'static>) -> impl Future<Output = bool> + Send;
}

/// Loads the artifact document a route names, for the access extractor.
pub trait ArtifactDocumentContext: Send + Sync + 'static {
    /// The document `document_id`, or `None` when it does not exist.
    fn load(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Option<DocumentBasic>, ArtifactError>> + Send;
}
