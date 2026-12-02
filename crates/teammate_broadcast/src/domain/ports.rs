//! Storage for broadcasts and their deliveries.

use std::future::Future;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::domain::models::{BroadcastKind, NewBroadcast, Pending, Received, Report, Sent};

/// Where broadcasts and each teammate's deliveries are kept.
pub trait BroadcastRepo: Send + Sync + 'static {
    /// Stores the broadcast and a delivery for every teammate it matches now,
    /// in one transaction, then wakes every waiting pull. A message whose id
    /// was sent before is not sent again: the earlier one is returned
    /// (`replayed`) when its content hash is the same, `None` when it differs.
    fn insert(
        &self,
        broadcast: &NewBroadcast,
        sent: Sending<'_>,
    ) -> impl Future<Output = Result<Option<Sent>, rootcause::Report>> + Send;

    /// The agent's unacknowledged deliveries, oldest first, and its standing
    /// stop or resume, which gets a delivery if none carried it yet (a
    /// teammate created or matched after it was sent). Each delivery is
    /// marked delivered the first time it is returned.
    fn pending(
        &self,
        agent_user_id: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Pending, rootcause::Report>> + Send;

    /// Marks the agent's deliveries of `ids` acknowledged; how many changed.
    fn ack(
        &self,
        agent_user_id: &str,
        ids: &[Uuid],
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<u64, rootcause::Report>> + Send;

    /// The stop standing for the agent, if one does.
    fn standing_stop(
        &self,
        agent_user_id: &str,
    ) -> impl Future<Output = Result<Option<Uuid>, rootcause::Report>> + Send;

    /// How many deliveries made before `before` are still unacknowledged,
    /// by kind: a teammate that is up and not reading its broadcasts.
    fn unacked(
        &self,
        before: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<(BroadcastKind, u64)>, rootcause::Report>> + Send;

    /// The broadcasts `agent_user_id`, a teammate of `team_id`, received,
    /// newest first: at most `limit`, sent at or after `since`, with `seq`
    /// below `before_seq`. `None` when it is not that team's teammate.
    fn received(
        &self,
        team_id: Uuid,
        agent_user_id: &str,
        since: DateTime<Utc>,
        before_seq: Option<i64>,
        limit: u16,
    ) -> impl Future<Output = Result<Option<Vec<Received>>, rootcause::Report>> + Send;

    /// The broadcast and every teammate's receipt of it.
    fn report(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<Report>, rootcause::Report>> + Send;
}

/// What the service adds to a broadcast as it is sent.
#[derive(Debug, Clone, Copy)]
pub struct Sending<'a> {
    /// The new broadcast's id.
    pub id: Uuid,
    /// SHA-256 of what it says.
    pub content_sha256: &'a [u8; 32],
    /// The span that sends it.
    pub traceparent: Option<&'a str>,
}
