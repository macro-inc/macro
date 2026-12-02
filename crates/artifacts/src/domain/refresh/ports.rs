//! What refreshes need from the outside.

use std::future::Future;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use crate::domain::error::ArtifactError;
use crate::domain::refresh::models::{RoutineFacts, RoutineGrant, RoutineRevokeReason, RunStart};

/// Routine grants.
pub trait RoutineGrantStore: Send + Sync + 'static {
    /// The live routine grants of an artifact.
    fn live_grants(
        &self,
        document_id: &str,
    ) -> impl Future<Output = Result<Vec<RoutineGrant>, ArtifactError>> + Send;

    /// The live routine grant named `name`.
    fn live_grant(
        &self,
        document_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<Option<RoutineGrant>, ArtifactError>> + Send;

    /// Store `grant`, in one transaction that revokes as replaced the live
    /// routine grant of the same name, if any.
    fn approve(
        &self,
        grant: &RoutineGrant,
    ) -> impl Future<Output = Result<(), ArtifactError>> + Send;

    /// Revoke a live grant; `false` when it was no longer live.
    fn revoke(
        &self,
        grant_id: Uuid,
        reason: RoutineRevokeReason,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<bool, ArtifactError>> + Send;
}

/// Routines, read and run as their owner.
pub trait OwnerRoutines: Send + Sync + 'static {
    /// The routine as `owner` sees it; `None` when it is gone or they cannot
    /// see it.
    fn routine(
        &self,
        owner: &MacroUserIdStr<'static>,
        routine_id: Uuid,
    ) -> impl Future<Output = Result<Option<RoutineFacts>, ArtifactError>> + Send;

    /// Start a run now, as `owner`, who must own the routine.
    fn run_now(
        &self,
        owner: &MacroUserIdStr<'static>,
        routine_id: Uuid,
    ) -> impl Future<Output = Result<RunStart, ArtifactError>> + Send;
}
