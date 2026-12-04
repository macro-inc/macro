//! The shared-read use cases inbound adapters call.

use std::future::Future;

use chrono::{DateTime, Utc};
use entity_access::domain::models::EntityAccessReceipt;
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::{OwnerAccessLevel, ViewAccessLevel};
use uuid::Uuid;

use crate::domain::error::ArtifactError;
use crate::domain::shared_reads::models::{
    ExposingArtifact, GrantConfig, PublicVisitor, ServedRead, SharedReadPreview, SharedReadState,
    SharedReadsOverview,
};

/// Who is reading a shared read: someone who can view the artifact, or a
/// visitor on its public link. Both get the stored answer and nothing else.
#[derive(Debug, Clone, Copy)]
pub enum SharedReadReader<'a> {
    /// A person (or a page acting for them) who can view the artifact.
    Viewer(&'a EntityAccessReceipt<ViewAccessLevel>),
    /// A visitor whose anonymous token the public route verified.
    Visitor(&'a PublicVisitor),
}

impl SharedReadReader<'_> {
    /// The artifact read.
    pub fn document_id(&self) -> &str {
        match self {
            Self::Viewer(receipt) => &receipt.entity().entity_id,
            Self::Visitor(visitor) => visitor.document_id(),
        }
    }
}

/// List, preview, approve, revoke, refresh and serve shared reads.
pub trait SharedReadsApi: Send + Sync + 'static {
    /// Every read the artifact declares or serves, for its Access tab.
    fn overview(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<SharedReadsOverview, ArtifactError>> + Send;

    /// What approving `name` would share: the declared query's answer run
    /// with the owner's access, and who gains it.
    fn preview(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
    ) -> impl Future<Output = Result<SharedReadPreview, ArtifactError>> + Send;

    /// Approve `name`, which must declare `saved_query` now. Only the
    /// recorded owner, holding Owner on the query's database, may.
    /// `config.frozen` stores the answer once; otherwise it is kept up to
    /// date, except while the artifact's public page serves, unless
    /// `config.current_on_public_link`.
    fn approve(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
        saved_query: Uuid,
        config: GrantConfig,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<SharedReadState, ArtifactError>> + Send;

    /// Stop sharing `name`.
    fn revoke(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Re-run `name` now, as its approver.
    fn refresh(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<SharedReadState, ArtifactError>> + Send;

    /// The stored answer of `name`, for a viewer or a public visitor.
    fn serve(
        &self,
        reader: SharedReadReader<'_>,
        name: &str,
    ) -> impl Future<Output = Result<ServedRead, ArtifactError>> + Send;

    /// The artifacts serving a read of `database_id`, for a person who can
    /// view that database.
    fn exposing(
        &self,
        user: &MacroUserIdStr<'static>,
        database_id: Uuid,
    ) -> impl Future<Output = Result<Vec<ExposingArtifact>, ArtifactError>> + Send;
}

/// Keeping stored answers current: the refresher and the database-event
/// consumer drive these.
pub trait SharedReadMaintenance: Send + Sync + 'static {
    /// Refresh up to `limit` due reads; how many were taken.
    fn refresh_due(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> impl Future<Output = Result<usize, ArtifactError>> + Send;

    /// The database's rows or schema changed; how many reads became due.
    fn database_changed(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<u64, ArtifactError>> + Send;

    /// The database is gone; how many reads stopped.
    fn database_deleted(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<u64, ArtifactError>> + Send;
}

impl<T: SharedReadMaintenance> SharedReadMaintenance for std::sync::Arc<T> {
    async fn refresh_due(&self, now: DateTime<Utc>, limit: i64) -> Result<usize, ArtifactError> {
        T::refresh_due(self, now, limit).await
    }

    async fn database_changed(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<u64, ArtifactError> {
        T::database_changed(self, database_id, now).await
    }

    async fn database_deleted(
        &self,
        database_id: Uuid,
        now: DateTime<Utc>,
    ) -> Result<u64, ArtifactError> {
        T::database_deleted(self, database_id, now).await
    }
}
