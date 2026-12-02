//! Storage for broadcasts and their deliveries.

use std::future::Future;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::domain::models::{BroadcastKind, Delivery, NewBroadcast, Report, Sent};

/// Where broadcasts and each teammate's deliveries are kept.
pub trait BroadcastRepo: Send + Sync + 'static {
    /// Stores the broadcast and a delivery for every teammate it matches now,
    /// in one transaction, then wakes every waiting pull.
    fn insert(
        &self,
        broadcast: &NewBroadcast,
        sent: Sending<'_>,
    ) -> impl Future<Output = Result<Sent, rootcause::Report>> + Send;

    /// The agent's unacknowledged deliveries, oldest first, after adding
    /// its standing stop or resume if no delivery has carried it yet (a
    /// teammate created or matched after the broadcast was sent). Each is
    /// marked delivered the first time it is returned.
    fn pending(
        &self,
        agent_user_id: &str,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<Vec<Delivery>, rootcause::Report>> + Send;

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

    /// The broadcast and every teammate's receipt of it.
    fn report(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<Report>, rootcause::Report>> + Send;
}

/// What the service adds to a broadcast as it is sent.
#[derive(Debug, Clone, Copy)]
pub struct Sending<'a> {
    pub id: Uuid,
    pub sent_by: &'a str,
    pub content_sha256: &'a [u8; 32],
    pub traceparent: Option<&'a str>,
}
