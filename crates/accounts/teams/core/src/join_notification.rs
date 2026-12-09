//! Durable handoff from team admission to the notification ingress.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
pub use model_notifications::TeamMemberJoinMethod;
use uuid::Uuid;

use crate::model::TeamError;

/// One admission, with its own notification id even when a former member rejoins.
#[derive(Clone)]
pub struct TeamJoinNotification {
    /// Stable notification id for this admission.
    pub id: Uuid,
    /// The team that admitted the member.
    pub team_id: Uuid,
    /// The account admitted to the team.
    pub member_id: MacroUserIdStr<'static>,
    /// How the team admitted the member.
    pub method: TeamMemberJoinMethod,
    /// Whether the original admission completed all its steps.
    pub confirmed: bool,
    /// Propagates the trace from the original admission to the relay.
    pub traceparent: Option<String>,
}

/// A notification held by the relay until its lease expires.
pub struct LeasedTeamJoinNotification {
    /// The underlying admission and its outstanding steps.
    pub join: TeamJoinNotification,
    /// Identifies the claim so stale workers cannot acknowledge a later claim.
    pub lease_id: Uuid,
    /// Time the admission reached the notification outbox.
    pub created_at: DateTime<Utc>,
}

/// The current audience and title for a join notification.
pub struct TeamJoinAudience {
    /// The current team name.
    pub team_name: String,
    /// Current recipients.
    pub recipient_ids: HashSet<MacroUserIdStr<'static>>,
}

/// Persistence used by the delivery worker.
pub trait TeamJoinOutbox: Send + Sync {
    /// Lease up to the fixed worker batch limit, including expired leases.
    fn claim(
        &self,
    ) -> impl Future<Output = Result<Vec<LeasedTeamJoinNotification>, TeamError>> + Send;

    /// Stop retrying a still-unconfirmed admission after the recovery window.
    fn park_unconfirmed(
        &self,
        claimed: &LeasedTeamJoinNotification,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;

    /// Resolve current owners and admins, excluding the joiner.
    fn audience(
        &self,
        join: &TeamJoinNotification,
    ) -> impl Future<Output = Result<Option<TeamJoinAudience>, TeamError>> + Send;

    /// Check the lease remains current immediately before dispatch.
    fn can_dispatch(
        &self,
        claimed: &LeasedTeamJoinNotification,
    ) -> impl Future<Output = Result<bool, TeamError>> + Send;

    /// Acknowledge a sent or discarded job if the lease is still current.
    fn acknowledge(
        &self,
        claimed: &LeasedTeamJoinNotification,
    ) -> impl Future<Output = Result<(), TeamError>> + Send;
}
