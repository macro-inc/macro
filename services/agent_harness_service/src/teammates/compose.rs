//! Agent teammates as the harness runs them: every `/brain/*` route's
//! authenticator and rollout, their wakes, work log (with the take-over
//! worker) and monthly spending cap, composed once.

use std::sync::Arc;

use axum::Router;
use macro_authorization::{MacroAuthorizationService, MacroAuthorizationState};
use teammate_billing::domain::ports::{SpendingCap, SystemClock};

use super::{
    Access, HarnessTeams, Spending, SpendingReads, TakeOverSync, TeammateRoutes, Wakes, WorkLog,
    WorkLogReads, cap, router, spawn_worker, spending, spending_router, wakes, work_log,
    work_log_reads_router,
};
use crate::anthropic_gateway::{
    AnthropicBrains,
    brain::{BrainAuthenticator, BrainRollout, HeldBrains, PgBrainAuthenticator},
};

/// What composing the teammates takes.
pub(crate) struct Composition<'a> {
    pub(crate) pool: &'a sqlx::PgPool,
    /// Screen take-overs, which hold a teammate's brain while a person drives.
    pub(crate) screens: &'a Arc<crate::computers::screen::Screens>,
    /// `enable-agent-teammates` for each teammate's creator; none is off.
    pub(crate) flags: Option<feature_flags::outbound::posthog::PostHogFeatureFlags>,
    pub(crate) entity_access: &'a Arc<Access>,
    /// Where the take-over worker runs.
    pub(crate) tasks: &'a tokio_util::task::TaskTracker,
    pub(crate) shutdown: &'a tokio_util::sync::CancellationToken,
}

/// The teammates' parts the harness's routes share.
pub(crate) struct Teammates {
    /// Every `/brain/*` route authenticates through this one, held while a
    /// person drives the agent's computer.
    pub(crate) brains: Arc<dyn BrainAuthenticator>,
    /// Every brain route serves only agents with agent teammates on for
    /// their creator.
    pub(crate) rollout: BrainRollout,
    wakes: Arc<Wakes>,
    work_log: Arc<WorkLog>,
    spending: Arc<Spending>,
    cap: Arc<dyn SpendingCap>,
}

impl Teammates {
    /// Compose them, and start the take-over worker on `tasks`.
    pub(crate) fn compose(parts: Composition<'_>) -> Self {
        let pool = parts.pool;
        let brains: Arc<dyn BrainAuthenticator> = Arc::new(HeldBrains::new(
            Arc::new(PgBrainAuthenticator::new(pool.clone())),
            Arc::clone(parts.screens),
            parts.shutdown.clone(),
        ));
        let rollout = parts
            .flags
            .map(|flags| {
                BrainRollout::new(
                    agent_credentials::rollout::PgAgentCreators::new(pool.clone()),
                    flags,
                )
            })
            .unwrap_or_default();
        let teams = HarnessTeams::new(pool.clone(), Arc::clone(parts.entity_access));
        let wakes = wakes(pool.clone());
        let work_log = work_log(pool.clone(), Arc::clone(parts.entity_access), teams.clone());
        spawn_worker(
            TakeOverSync {
                work_log: Arc::clone(&work_log),
                screens: computer_screen::outbound::pg::PgScreenRepo::new(pool.clone()),
                teams: teams.clone(),
                clock: SystemClock,
            },
            parts.tasks,
            parts.shutdown.clone(),
        );
        let spending = spending(pool.clone(), teams);
        let cap = cap(
            Arc::clone(&spending),
            Arc::clone(&wakes),
            Arc::clone(&work_log),
        );
        Self {
            brains,
            rollout,
            wakes,
            work_log,
            spending,
            cap,
        }
    }

    /// The monthly spending cap every brain route asks.
    pub(crate) fn cap(&self) -> Arc<dyn SpendingCap> {
        Arc::clone(&self.cap)
    }

    /// `/brain/anthropic`'s teammates, stamping answers' ends on `tasks`.
    pub(crate) fn anthropic(&self, tasks: &tokio_util::task::TaskTracker) -> AnthropicBrains {
        AnthropicBrains {
            authenticator: Arc::clone(&self.brains),
            rollout: self.rollout.clone(),
            wakes: Arc::clone(&self.wakes) as Arc<dyn super::WakeStamper>,
            cap: self.cap(),
            tasks: tasks.clone(),
        }
    }

    /// `/brain/teammate/*`: the runtime's own calls.
    pub(crate) fn routes(&self) -> Router {
        router(TeammateRoutes {
            wakes: Arc::clone(&self.wakes),
            work_log: Arc::clone(&self.work_log),
            spending: Arc::clone(&self.spending),
            brains: Arc::clone(&self.brains),
            rollout: self.rollout.clone(),
        })
    }

    /// People's teammate routes: the work log, the team's month and limits.
    pub(crate) fn people<Auth>(&self, authorization: &Auth) -> Router
    where
        Auth: MacroAuthorizationService + Clone,
    {
        work_log_reads_router(WorkLogReads {
            work_log: Arc::clone(&self.work_log),
            authorization_state: MacroAuthorizationState::new(Arc::new(authorization.clone())),
        })
        .merge(spending_router(SpendingReads {
            spending: Arc::clone(&self.spending),
            authorization_state: MacroAuthorizationState::new(Arc::new(authorization.clone())),
        }))
    }
}
