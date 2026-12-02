//! The refresh use cases inbound adapters call.

use std::future::Future;

use chrono::{DateTime, Utc};
use entity_access::domain::models::EntityAccessReceipt;
use models_permissions::share_permission::access_level::{OwnerAccessLevel, ViewAccessLevel};
use uuid::Uuid;

use crate::domain::error::ArtifactError;
use crate::domain::refresh::models::{
    RefreshAnswer, RefreshOverview, RefreshPreview, RefreshRunStatus, RefreshState,
};

/// List, preview, approve and revoke refreshes, and run them for a page.
pub trait RefreshApi: Send + Sync + 'static {
    /// Every refresh the artifact declares or serves, for its Access tab.
    fn overview(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<RefreshOverview, ArtifactError>> + Send;

    /// What approving `name` would let pages run.
    fn preview(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
    ) -> impl Future<Output = Result<RefreshPreview, ArtifactError>> + Send;

    /// Approve `name`, which must declare `routine_id` and `gap_seconds`
    /// now. Only the recorded owner, who must own the routine, may.
    fn approve(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
        routine_id: Uuid,
        gap_seconds: u32,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<RefreshState, ArtifactError>> + Send;

    /// Stop letting pages run `name`.
    fn revoke(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// A page asks for `name` to run now: started only past the gap.
    fn request(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        name: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<RefreshAnswer, ArtifactError>> + Send;

    /// When `name`'s routine last ran and whether a run is in progress.
    fn status(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        name: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<RefreshRunStatus, ArtifactError>> + Send;
}
