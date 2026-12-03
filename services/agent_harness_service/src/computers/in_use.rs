//! [`ComputersInUse`] for relief: a computer is in use while someone watches
//! or drives its screen, or any agent bound to its harness has a session
//! with work under way (a turn not yet ended, or prompts queued). Asked only
//! for quiet guests on a host under memory pressure, so a handful of reads
//! per pass at most. It is a snapshot: relief takes no lock against a
//! screen opening between it and the suspend, so a screen opened in that
//! window sees the computer go off, and opening it again wakes it.

use std::collections::HashSet;

use agent_session_core::ports::RuntimeSessionLookup;
use agent_session_outbound::runtime_sessions::PgRuntimeSessions;
use bots_core::ports::HarnessAssignments;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use computer_screen_core::ports::ScreenRepo as _;
use computer_screen_core::service::SESSION_FRESH_FOR;
use computer_screen_outbound::pg::PgScreenRepo;
use hosted_runtimes_core::ids::ComputerId;
use hosted_runtimes_outbound::pg::PgComputerRepo;
use sqlx::PgPool;
use {
    hosted_runtimes_core::ports::ComputerRepo, hosted_runtimes_core::ports::ComputersInUse,
    hosted_runtimes_core::ports::ComputersInUseFuture,
};

/// Screens and agent sessions on each computer, from Postgres.
pub struct SessionsInUse {
    computers: PgComputerRepo,
    bots: PgBotsRepo,
    sessions: PgRuntimeSessions,
    screens: PgScreenRepo,
}

impl SessionsInUse {
    /// Read through `pool`.
    pub fn new(computers: PgComputerRepo, pool: PgPool) -> Self {
        Self {
            computers,
            bots: PgBotsRepo::new(pool.clone()),
            screens: PgScreenRepo::new(pool.clone()),
            sessions: PgRuntimeSessions(pool),
        }
    }

    async fn in_use_now(
        &self,
        candidates: &[ComputerId],
    ) -> Result<HashSet<ComputerId>, rootcause::Report> {
        let mut in_use: HashSet<ComputerId> = self
            .screens
            .computers_in_use(candidates, SESSION_FRESH_FOR)
            .await
            .map_err(rootcause::Report::new)?
            .into_iter()
            .collect();
        for computer_id in candidates {
            if in_use.contains(computer_id) {
                continue;
            }
            let harness = self
                .computers
                .get(*computer_id)
                .await
                .map_err(rootcause::Report::new)?
                .and_then(|record| record.into_healthy().ok())
                .and_then(|computer| computer.harness_id);
            let Some(harness) = harness else {
                continue;
            };
            let bots = self
                .bots
                .bots_on_harness(harness)
                .await
                .map_err(rootcause::Report::new)?;
            if !self
                .sessions
                .bots_with_live_work(&bots)
                .await
                .map_err(rootcause::Report::new)?
                .is_empty()
            {
                in_use.insert(*computer_id);
            }
        }
        Ok(in_use)
    }
}

impl ComputersInUse for SessionsInUse {
    fn in_use<'a>(&'a self, candidates: &'a [ComputerId]) -> ComputersInUseFuture<'a> {
        Box::pin(self.in_use_now(candidates))
    }
}
