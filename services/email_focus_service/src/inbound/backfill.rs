//! Fill an inbox as soon as it joins the Focus rollout: as soon as its owner,
//! or a user it is linked to, gets the flag.
//!
//! Every [`LOOK_INTERVAL`] the worker looks at every connected inbox's place
//! in the rollout, evaluating the flag in memory, so a look asks PostHog nothing.
//! An enrolled inbox this process hasn't filled yet is backfilled in two
//! passes: first its last [`FIRST_FILL_DAYS`] days, the top of the Focus tab,
//! then the rest of the window, reading due dates only for threads with mail
//! in those last days. Every first pass waiting goes before any second one,
//! so a rollout step that enrolls many inboxes at once shows each of them a
//! filled tab before any is filled to the bottom. Each pass classifies the
//! inbox's stale threads newest first, [`THREADS_AT_ONCE`] at a time, with
//! [`INBOXES_AT_ONCE`] passes running, the earliest found first.
//!
//! So an inbox that joins is filled without waiting for mail. Each finished
//! pass is written to the store, which the worker reads before its first look:
//! after a restart an inbox already filled is left to the sweep, one whose top
//! was filled takes only the rest, and one that left the rollout is forgotten,
//! so it is filled again from the start if it joins again.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    future::Future,
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use futures::{StreamExt as _, stream::FuturesUnordered};
use rootcause::Report;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use {
    email_core::focus::DueDateExtractor, email_core::focus::DueDates,
    email_core::focus::FocusClassifier, email_core::focus::FocusEnrollment,
    email_core::focus::FocusInboxOwner, email_core::focus::FocusInboxProgress,
    email_core::focus::FocusNotifier, email_core::focus::FocusService,
    email_core::focus::FocusStore, email_core::focus::ProfileSource,
    email_core::focus::SweepReport,
};

use crate::metrics::{FocusMetrics, Metric};

#[cfg(test)]
mod test;

/// How often every connected inbox's place in the rollout is looked at. A
/// person who joins is found within this plus the flag definitions' poll
/// interval.
const LOOK_INTERVAL: Duration = Duration::from_secs(60);
/// Inboxes whose places are read at once during a look.
const FLAG_CHECKS_AT_ONCE: usize = 16;
/// Days of mail the first pass covers: the top of the Focus tab.
const FIRST_FILL_DAYS: i64 = 3;
/// Backfill passes running at once.
const INBOXES_AT_ONCE: usize = 2;
/// Threads of one inbox at the classifier at once. With [`INBOXES_AT_ONCE`],
/// at most 16 classifications from backfills, beside the event stream's 16.
const THREADS_AT_ONCE: usize = 8;

/// Which part of the window a pass fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pass {
    /// The last [`FIRST_FILL_DAYS`] days.
    First,
    /// The whole window.
    Rest,
}

impl Pass {
    /// Due dates for the top of the tab only: the rest of the window reads none
    /// for threads last active before `first_since`, which keeps a rollout
    /// step's cost to the extractor bounded. A thread with newer mail gets
    /// its date in either pass, so mail racing a pass is never left without one.
    fn due_dates(self, first_since: chrono::DateTime<chrono::Utc>) -> DueDates {
        match self {
            Self::First => DueDates::Read,
            Self::Rest => DueDates::ReadSince(first_since),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Rest => "rest",
        }
    }
}

/// An enrolled inbox waiting for a pass, with when it was found.
struct Waiting {
    inbox: FocusInboxOwner,
    found: Instant,
    /// Found after the worker's first look, so it joined the rollout while
    /// the worker ran: only these time how long a new inbox takes to fill. The
    /// first look after a restart finds every inbox not yet filled again.
    new: bool,
}

/// The inboxes found, waiting, being filled and filled.
#[derive(Default)]
struct Backfills {
    /// Inboxes waiting for their first pass, earliest found first.
    first: VecDeque<Waiting>,
    /// Inboxes whose first pass is done, waiting for the rest.
    rest: VecDeque<Waiting>,
    /// Inboxes with a pass running.
    running: HashSet<Uuid>,
    /// Inboxes whose top is filled, as the store has it, and not the rest.
    top_filled: HashSet<Uuid>,
    /// Inboxes filled, as the store has it.
    filled: HashSet<Uuid>,
    /// Inboxes whose pass stopped or failed, with when they were found and
    /// whether they were new, so their fill is timed from the first find.
    dropped: HashMap<Uuid, (Instant, bool)>,
    /// Whether the store's progress has been read since the worker started:
    /// no look queues anything before, or it would fill every inbox again.
    loaded: bool,
    /// Whether a look has found the enrolled inboxes since the worker started.
    looked: bool,
    /// Whether the classifier said stop: nothing new starts until the next look.
    paused: bool,
}

impl Backfills {
    /// Take what the store says was filled before the worker started.
    fn load(&mut self, progress: Vec<FocusInboxProgress>) {
        for inbox in progress {
            let link_id = inbox.inbox.link_id;
            if inbox.filled_at.is_some() {
                self.filled.insert(link_id);
            } else if inbox.top_filled_at.is_some() {
                self.top_filled.insert(link_id);
            }
        }
        self.loaded = true;
    }

    /// Queue the enrolled inboxes not yet filled, the rest of the window for
    /// those whose top is filled; drop the waiting ones that left. An inbox
    /// still waiting keeps its place and takes who it is linked to now.
    /// Returns the inboxes with progress stored that left the rollout, for the
    /// store to forget (see [`Self::forgot`]); an inbox whose place is
    /// `unknown` is kept as it is.
    fn found(
        &mut self,
        enrolled: Vec<FocusInboxOwner>,
        unknown: &[Uuid],
        now: Instant,
    ) -> Vec<Uuid> {
        let current: HashMap<Uuid, &FocusInboxOwner> = enrolled
            .iter()
            .map(|inbox| (inbox.link_id, inbox))
            .collect();
        let unknown: HashSet<&Uuid> = unknown.iter().collect();
        let left = self
            .filled
            .iter()
            .chain(&self.top_filled)
            .filter(|link_id| !current.contains_key(*link_id) && !unknown.contains(link_id))
            .copied()
            .collect();
        self.dropped
            .retain(|link_id, _| current.contains_key(link_id));
        for queue in [&mut self.first, &mut self.rest] {
            queue.retain_mut(|waiting| match current.get(&waiting.inbox.link_id) {
                Some(inbox) => {
                    waiting.inbox = (*inbox).clone();
                    true
                }
                None => false,
            });
        }
        for inbox in enrolled {
            let known = self.filled.contains(&inbox.link_id)
                || self.running.contains(&inbox.link_id)
                || self
                    .first
                    .iter()
                    .chain(&self.rest)
                    .any(|waiting| waiting.inbox.link_id == inbox.link_id);
            if !known {
                let (found, new) = self
                    .dropped
                    .remove(&inbox.link_id)
                    .unwrap_or((now, self.looked));
                let queue = if self.top_filled.contains(&inbox.link_id) {
                    &mut self.rest
                } else {
                    &mut self.first
                };
                queue.push_back(Waiting { inbox, found, new });
            }
        }
        self.looked = true;
        self.paused = false;
        left
    }

    /// The store forgot `left`: one that joins again is filled from the start.
    fn forgot(&mut self, left: &[Uuid]) {
        for link_id in left {
            self.filled.remove(link_id);
            self.top_filled.remove(link_id);
        }
    }

    /// The next pass to run, if one may start now: first passes before the rest.
    fn next(&mut self) -> Option<(Waiting, Pass)> {
        if self.paused || self.running.len() >= INBOXES_AT_ONCE {
            return None;
        }
        let next = match self.first.pop_front() {
            Some(waiting) => (waiting, Pass::First),
            None => (self.rest.pop_front()?, Pass::Rest),
        };
        self.running.insert(next.0.inbox.link_id);
        Some(next)
    }

    /// Record how a pass ended. A first pass done queues the rest; a pass the
    /// classifier stopped, that failed, that found the inbox out of the
    /// rollout or whose end wasn't stored is dropped, so the next look queues
    /// the inbox again if it is in then, with who it is linked to then.
    fn done(&mut self, waiting: Waiting, pass: Pass, completed: bool, stop: bool) {
        self.running.remove(&waiting.inbox.link_id);
        match (pass, completed) {
            (Pass::First, true) => {
                self.top_filled.insert(waiting.inbox.link_id);
                self.rest.push_back(waiting);
            }
            (Pass::Rest, true) => {
                self.top_filled.remove(&waiting.inbox.link_id);
                self.filled.insert(waiting.inbox.link_id);
            }
            (_, false) => {
                self.dropped
                    .insert(waiting.inbox.link_id, (waiting.found, waiting.new));
            }
        }
        if stop {
            self.paused = true;
        }
    }
}

struct Finished {
    waiting: Waiting,
    pass: Pass,
    started: Instant,
    report: Result<SweepReport, Report>,
    /// Why a completed pass couldn't be stored, if it couldn't.
    unstored: Option<Report>,
}

/// Whether a pass went through the inbox: it was in the rollout from start to
/// end and the classifier didn't stop it. Threads that failed don't count
/// against it; the sweep reads them again.
fn completed(report: &SweepReport) -> bool {
    report.inboxes == 1 && report.inboxes_left == 0 && !report.stopped_early
}

/// Store that `pass`, begun at `started`, went through `link_id`.
async fn store_pass<S, P, C, N, D, E>(
    service: &FocusService<S, P, C, N, D, E>,
    link_id: Uuid,
    pass: Pass,
    started: chrono::DateTime<chrono::Utc>,
    report: &SweepReport,
) -> Result<(), Report>
where
    S: FocusStore,
    P: ProfileSource,
    C: FocusClassifier,
    N: FocusNotifier,
    D: DueDateExtractor,
    E: FocusEnrollment,
{
    match pass {
        Pass::First => service.top_filled(link_id, started).await,
        Pass::Rest => service.filled(link_id, started, report).await,
    }
}

type Running = FuturesUnordered<Pin<Box<dyn Future<Output = Finished> + Send>>>;

/// Look for newly enrolled inboxes every [`LOOK_INTERVAL`] and fill them until
/// `shutdown`; a backfill cut short by shutdown is redone after the restart.
pub async fn run_backfills<S, P, C, N, D, E>(
    service: Arc<FocusService<S, P, C, N, D, E>>,
    window_days: u16,
    metrics: FocusMetrics,
    shutdown: CancellationToken,
) -> Result<(), Report>
where
    S: FocusStore,
    P: ProfileSource,
    C: FocusClassifier,
    N: FocusNotifier,
    D: DueDateExtractor,
    E: FocusEnrollment,
{
    let window = chrono::Duration::days(i64::from(window_days));
    let first_window = window.min(chrono::Duration::days(FIRST_FILL_DAYS));
    let mut ticker = tokio::time::interval(LOOK_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut backfills = Backfills::default();
    let mut running = Running::new();
    loop {
        tokio::select! {
            biased;
            () = shutdown.cancelled() => return Ok(()),
            Some(finished) = running.next(), if !running.is_empty() => {
                finish(&mut backfills, finished, &metrics);
            }
            _ = ticker.tick() => {
                if !backfills.loaded {
                    match service.inbox_progress().await {
                        Ok(progress) => backfills.load(progress),
                        Err(error) => {
                            tracing::error!(error = ?error, "focus backfill progress read failed");
                            continue;
                        }
                    }
                }
                // Backfills go on while the look runs.
                let look = service.enrolled_inboxes(FLAG_CHECKS_AT_ONCE);
                tokio::pin!(look);
                let enrolled = loop {
                    tokio::select! {
                        biased;
                        () = shutdown.cancelled() => return Ok(()),
                        enrolled = &mut look => break enrolled,
                        Some(finished) = running.next(), if !running.is_empty() => {
                            finish(&mut backfills, finished, &metrics);
                        }
                    }
                };
                match enrolled {
                    Ok(enrolled) => {
                        count_look(&metrics, enrolled.enrolled.len(), enrolled.unknown.len());
                        let left = backfills.found(enrolled.enrolled, &enrolled.unknown, Instant::now());
                        // Kept until the store forgets them, so a failure is
                        // retried at the next look.
                        match service.forget_inboxes(&left).await {
                            Ok(()) => backfills.forgot(&left),
                            Err(error) => tracing::error!(error = ?error, inboxes = left.len(), "focus backfill could not forget inboxes that left"),
                        }
                    }
                    Err(error) => tracing::error!(error = ?error, "focus enrollment look failed"),
                }
            }
        }
        while let Some((waiting, pass)) = backfills.next() {
            let service = Arc::clone(&service);
            let window = match pass {
                Pass::First => first_window,
                Pass::Rest => window,
            };
            running.push(Box::pin(async move {
                let started = Instant::now();
                let started_at = chrono::Utc::now();
                let report = service
                    .backfill(
                        &waiting.inbox,
                        window,
                        THREADS_AT_ONCE,
                        pass.due_dates(started_at - first_window),
                    )
                    .await;
                let unstored = match &report {
                    Ok(report) if completed(report) => {
                        store_pass(&service, waiting.inbox.link_id, pass, started_at, report)
                            .await
                            .err()
                    }
                    _ => None,
                };
                Finished {
                    waiting,
                    pass,
                    started,
                    report,
                    unstored,
                }
            }));
        }
    }
}

/// Record what a look found.
#[expect(
    clippy::cast_precision_loss,
    reason = "inbox counts are far below 2^52"
)]
fn count_look(metrics: &FocusMetrics, enrolled: usize, unknown: usize) {
    metrics.observe(Metric::EnrolledInboxes, enrolled as f64);
    if unknown > 0 {
        metrics.add(Metric::EnrollmentUnknown, unknown as f64);
    }
}

/// Log how a pass went and record it.
fn finish(backfills: &mut Backfills, finished: Finished, metrics: &FocusMetrics) {
    let Finished {
        waiting,
        pass,
        started,
        report,
        unstored,
    } = finished;
    let link_id = waiting.inbox.link_id;
    let waited = started.duration_since(waiting.found).as_secs_f64();
    let took = started.elapsed().as_secs_f64();
    let since_found = waiting.found.elapsed().as_secs_f64();
    let (completed, stop) = match &report {
        Ok(report) => {
            tracing::info!(
                %link_id,
                pass = pass.name(),
                enrolled = report.inboxes == 1,
                left_rollout = report.inboxes_left > 0,
                candidates = report.candidates,
                classified = report.classified,
                redecided = report.redecided,
                skipped = report.skipped,
                failed = report.failed,
                stopped_early = report.stopped_early,
                waited_secs = waited,
                took_secs = took,
                since_found_secs = since_found,
                "focus backfill pass finished"
            );
            // An inbox that read as out of the rollout, at the start or
            // partway through, was not filled: the pass may have asked people
            // it is no longer linked to.
            let completed = completed(report);
            if let Some(error) = &unstored {
                metrics.add(Metric::BackfillPassFailures, 1.0);
                tracing::error!(error = ?error, %link_id, pass = pass.name(), "focus backfill pass could not be stored");
            }
            let completed = completed && unstored.is_none();
            // Timed only once the whole inbox went through: a pass with
            // failed threads did not fill it either.
            if waiting.new && completed && report.failed == 0 {
                let filled = match pass {
                    Pass::First => Metric::BackfillTopFilledSeconds,
                    Pass::Rest => Metric::BackfillFilledSeconds,
                };
                metrics.observe(filled, since_found);
            }
            (completed, report.stopped_early)
        }
        Err(error) => {
            metrics.add(Metric::BackfillPassFailures, 1.0);
            tracing::error!(error = ?error, %link_id, pass = pass.name(), "focus backfill pass failed");
            (false, false)
        }
    };
    backfills.done(waiting, pass, completed, stop);
}
