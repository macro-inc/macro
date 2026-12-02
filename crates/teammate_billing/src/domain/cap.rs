//! The monthly spending cap on teammates' model calls: the one check every
//! brain route asks, whatever the provider.

use std::{future::Future, pin::Pin, sync::Arc};

use tracing::{Instrument, field::Empty};

use agent_wake::WakeId;

use super::{
    models::WakeStamp,
    ports::{
        CapCall, CapRefusal, Clock, ReachedLog, SpendingCap, SpendingStore, Teams, UsageCost,
        WakeLedger,
    },
    service::TeammateWakes,
    spending::{BudgetGate, TeammateSpending},
};

/// The cap over [`TeammateSpending`]: it stamps the call's wake, then lets the
/// call go ahead unless a limit is reached and the call is not part of the
/// work in hand. The month's first refusal is told on [`ReachedLog`].
pub struct TeammateCap<S, T, U, L, C, R> {
    spending: Arc<TeammateSpending<S, T, U, L, C>>,
    wakes: Arc<TeammateWakes<L, C>>,
    reached: R,
}

impl<S, T, U, L, C, R> TeammateCap<S, T, U, L, C, R> {
    /// Compose the cap.
    pub fn new(
        spending: Arc<TeammateSpending<S, T, U, L, C>>,
        wakes: Arc<TeammateWakes<L, C>>,
        reached: R,
    ) -> Self {
        Self {
            spending,
            wakes,
            reached,
        }
    }
}

impl<S, T, U, L, C, R> TeammateCap<S, T, U, L, C, R>
where
    L: WakeLedger,
    C: Clock,
{
    /// Stamp the call on its wake once it is gated: an allowed call always;
    /// a refused one only on a wake that already ran, so a refusal never
    /// starts one. A failed stamp never changes the answer: the wake's next
    /// stamp catches it up.
    async fn stamp_after(&self, call: CapCall<'_>, wake: WakeId, allowed: bool) {
        if !allowed {
            match self.wakes.wake(call.agent, wake).await {
                Ok(Some(_)) => {}
                Ok(None) => return,
                Err(error) => {
                    tracing::error!(error = ?error, "could not read a teammate's wake");
                    return;
                }
            }
        }
        let stamp = WakeStamp {
            wake,
            agent: call.agent.clone(),
            team_id: call.team_id,
        };
        if let Err(error) = self.wakes.stamp(&stamp).await {
            tracing::error!(error = ?error, "could not stamp a teammate's wake");
        }
    }
}

impl<S, T, U, L, C, R> SpendingCap for TeammateCap<S, T, U, L, C, R>
where
    S: SpendingStore,
    T: Teams,
    U: UsageCost,
    L: WakeLedger,
    C: Clock,
    R: ReachedLog,
{
    fn check<'a>(
        &'a self,
        call: CapCall<'a>,
    ) -> Pin<Box<dyn Future<Output = Result<(), CapRefusal>> + Send + 'a>> {
        let span =
            tracing::info_span!("teammate.cap.check", agent.wake.id = Empty, outcome = Empty,);
        if let Some(wake) = call.wake {
            span.record("agent.wake.id", tracing::field::display(wake));
        }
        Box::pin(
            async move {
                let span = tracing::Span::current();
                // Gated against the wakes as they stood before this call, so
                // a wake this call starts is new work, never the work in hand.
                let outcome = match self.spending.gate(call.agent, call.wake).await {
                    Ok(BudgetGate::Open) => Ok(()),
                    Ok(BudgetGate::Reached {
                        month,
                        spent_minor,
                        limit_minor,
                        first,
                        finishing,
                    }) => {
                        if first
                            && let Err(error) = self
                                .reached
                                .reached(
                                    call.agent,
                                    call.team_id,
                                    month.start,
                                    spent_minor,
                                    limit_minor,
                                )
                                .await
                        {
                            tracing::error!(error = ?error, "could not tell that a teammate reached its spending limit");
                        }
                        if finishing {
                            Ok(())
                        } else {
                            Err(CapRefusal::Reached)
                        }
                    }
                    // The gate's span records the error.
                    Err(_) => Err(CapRefusal::Unavailable),
                };
                if let Some(wake) = call.wake {
                    self.stamp_after(call, wake, outcome.is_ok()).await;
                }
                span.record(
                    "outcome",
                    match outcome {
                        Ok(()) => "open",
                        Err(CapRefusal::Reached) => "reached",
                        Err(CapRefusal::Unavailable) => "unavailable",
                    },
                );
                outcome
            }
            .instrument(span),
        )
    }
}
