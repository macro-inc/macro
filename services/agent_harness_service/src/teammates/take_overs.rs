//! The worker that logs take-overs and hand-backs of teammates' computers on
//! their work logs, from the screen audit.

#[cfg(test)]
mod test;

use std::{collections::HashMap, sync::Arc, time::Duration};

use macro_user_id::user_id::MacroUserIdStr;
use teammate_billing_core::ports::Clock;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::field::Empty;
use uuid::Uuid;
use {
    computer_screen_core::models::DriveEnd, computer_screen_outbound::pg::AgentDrive,
    computer_screen_outbound::pg::PgScreenRepo,
};
use {
    teammate_work_log_core::models::Driver, teammate_work_log_core::models::HandBack,
    teammate_work_log_core::models::HandBackReason, teammate_work_log_core::models::NewWorkLog,
    teammate_work_log_core::models::WorkLogEvent, teammate_work_log_core::models::WriteOutcome,
};

use super::{HarnessTeams, WorkLog};

/// How often the worker logs take-overs.
const PASS_EVERY: Duration = Duration::from_secs(60);

/// How far back each pass looks for take-overs to log. Rows are idempotent,
/// so overlapping passes write each once.
const TAKE_OVER_LOOKBACK: chrono::TimeDelta = chrono::TimeDelta::hours(2);

/// Take-overs read per pass.
const TAKE_OVERS_PER_PASS: i64 = 500;

/// What the take-over worker needs.
pub(crate) struct TakeOverSync<C> {
    pub(crate) work_log: Arc<WorkLog>,
    pub(crate) screens: PgScreenRepo,
    pub(crate) teams: HarnessTeams,
    pub(crate) clock: C,
}

/// The rows one drive puts on its teammate's work log: the take-over, and
/// the hand-back once it ended (a refused take-over never started).
fn rows_of(drive: &AgentDrive, team_id: Uuid) -> Vec<NewWorkLog> {
    let take_over = NewWorkLog {
        id: Uuid::new_v5(&drive.id, b"take_over"),
        agent: drive.agent.clone(),
        team_id,
        wake_id: None,
        task_id: None,
        event: WorkLogEvent::TakeOver(Driver {
            driver_user_id: drive.driver.clone(),
        }),
        summary: "A person took over the computer".to_string(),
        links: Vec::new(),
        occurred_at: Some(drive.started_at),
    };
    let (Some(ended_at), Some(end)) = (drive.ended_at, drive.end) else {
        return vec![take_over];
    };
    let (reason, summary) = match end {
        DriveEnd::Refused => return Vec::new(),
        DriveEnd::HandBack => (
            HandBackReason::HandBack,
            "The person handed the computer back",
        ),
        DriveEnd::Lapsed => (
            HandBackReason::Lapsed,
            "The computer went back to the teammate after the person went quiet",
        ),
        DriveEnd::Unpaused => (
            HandBackReason::Unpaused,
            "The computer went back to the teammate because it could not stay paused",
        ),
    };
    let hand_back = NewWorkLog {
        id: Uuid::new_v5(&drive.id, b"hand_back"),
        event: WorkLogEvent::HandBack(HandBack {
            driver_user_id: drive.driver.clone(),
            reason,
        }),
        summary: summary.to_string(),
        occurred_at: Some(ended_at),
        ..take_over.clone()
    };
    vec![take_over, hand_back]
}

impl<C: Clock> TakeOverSync<C> {
    /// Log the take-overs of the last [`TAKE_OVER_LOOKBACK`]: ids derive from
    /// the drive, so each is written once. A drive of an account that is no
    /// longer a teammate is skipped and counted.
    #[tracing::instrument(
        name = "teammate.work_log.sync_take_overs",
        skip_all,
        fields(drives = Empty, written = Empty, not_teammates = Empty),
        err
    )]
    pub(crate) async fn pass(&self) -> Result<(), rootcause::Report> {
        let drives = self
            .screens
            .agent_drives_since(self.clock.now() - TAKE_OVER_LOOKBACK, TAKE_OVERS_PER_PASS)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        let mut teams: HashMap<MacroUserIdStr<'static>, Option<Uuid>> = HashMap::new();
        let (mut written, mut not_teammates, mut failed) = (0usize, 0usize, 0usize);
        for drive in &drives {
            let team = match teams.get(&drive.agent) {
                Some(team) => *team,
                None => {
                    let team = self.teams.team_of(&drive.agent).await?;
                    teams.insert(drive.agent.clone(), team);
                    team
                }
            };
            let Some(team_id) = team else {
                not_teammates += 1;
                continue;
            };
            for row in rows_of(drive, team_id) {
                match self.work_log.write_system(row).await {
                    Ok(WriteOutcome::Written) => written += 1,
                    Ok(WriteOutcome::Replayed) => {}
                    Err(error) => {
                        failed += 1;
                        tracing::warn!(error = ?error, "could not log a take-over; the next pass retries");
                    }
                }
            }
        }
        let span = tracing::Span::current();
        span.record("drives", drives.len());
        span.record("written", written);
        span.record("not_teammates", not_teammates);
        if failed > 0 {
            return Err(
                rootcause::report!("{failed} take-over rows were not logged").into_dynamic(),
            );
        }
        Ok(())
    }
}

/// Log take-overs every minute until `shutdown`, on `tasks`.
pub(crate) fn spawn_worker<C: Clock>(
    take_overs: TakeOverSync<C>,
    tasks: &TaskTracker,
    shutdown: CancellationToken,
) {
    tasks.spawn(async move {
        let mut every = tokio::time::interval(PASS_EVERY);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = shutdown.cancelled() => return,
                _ = every.tick() => {}
            }
            if let Err(error) = take_overs.pass().await {
                tracing::error!(error = ?error, "could not log take-overs; the next pass retries");
            }
        }
    });
}
