//! The teammate wake service: stamping wakes and finishing them.

use macro_user_id::user_id::MacroUserIdStr;
use tracing::{Level, field::Empty};

use super::{
    models::{BillingError, WakeId, WakeStamp},
    ports::{Clock, FinishOutcome, StampOutcome, WakeLedger},
};

fn internal<E: std::error::Error + Send + Sync + 'static>(error: E) -> BillingError {
    BillingError::Internal(rootcause::Report::new(error).into_dynamic())
}

/// The teammate wake service over its ports.
pub struct TeammateWakes<L, C> {
    ledger: L,
    clock: C,
}

impl<L: WakeLedger, C: Clock> TeammateWakes<L, C> {
    /// Compose the service.
    pub fn new(ledger: L, clock: C) -> Self {
        Self { ledger, clock }
    }

    /// The ledger, for readers that compose on it.
    pub fn ledger(&self) -> &L {
        &self.ledger
    }

    /// Record a model call of a teammate's wake, by the server's clock.
    #[tracing::instrument(
        name = "teammate.wake.stamp",
        skip_all,
        fields(agent.wake.id = %stamp.wake, outcome = Empty),
        err(level = Level::WARN)
    )]
    pub async fn stamp(&self, stamp: &WakeStamp) -> Result<StampOutcome, BillingError> {
        let outcome = self
            .ledger
            .stamp(stamp, self.clock.now())
            .await
            .map_err(internal)?;
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }

    /// The runtime says the wake finished.
    #[tracing::instrument(
        name = "teammate.wake.finish",
        skip_all,
        fields(agent.wake.id = %wake, outcome = Empty),
        err(level = Level::WARN)
    )]
    pub async fn finish(
        &self,
        agent: &MacroUserIdStr<'_>,
        wake: WakeId,
    ) -> Result<FinishOutcome, BillingError> {
        let outcome = self
            .ledger
            .finish(agent, wake, self.clock.now())
            .await
            .map_err(internal)?;
        tracing::Span::current().record("outcome", tracing::field::debug(outcome));
        Ok(outcome)
    }
}
