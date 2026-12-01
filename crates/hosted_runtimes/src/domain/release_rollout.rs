//! Rolling a release channel's runtime release out to its computers, a batch
//! at a time. [`plan_rollout`] decides one pass from what storage holds: the
//! channel, its computers and the update attempts of this rollout. Nothing
//! else is kept between passes, so any replica can run the next one.
//!
//! A rollout rolls the channel's candidate, or with none its target to
//! computers that do not run it yet (a new computer keeps its image's
//! runtime until then). Each computer belongs to the batch of its first
//! attempt. A batch starts only once every computer of the batch before it
//! runs the release or was excluded, and its downtime stayed within the
//! channel's limit; a busy or refused computer is retried in its own batch
//! after a backoff. A rollback halts the channel. When every computer runs
//! the candidate, or cannot, the candidate becomes the target.

use chrono::{DateTime, Duration, Utc};
use semver::Version;
use uuid::Uuid;

use crate::domain::ids::ComputerId;
use crate::domain::release_channel::{ChannelName, ReleaseChannel};
use crate::domain::runtime_update::{RuntimeUpdateKind, RuntimeUpdateOutcome};

/// The first wait before a busy or refused computer is tried again.
pub const RETRY_FIRST: Duration = Duration::minutes(5);
/// The longest wait between tries of one computer.
pub const RETRY_MAX: Duration = Duration::hours(1);
/// How long a rollout's bundle download URL is valid: longer than an
/// update's deadline, so a retried claim still downloads.
pub const BUNDLE_URL_LIFETIME: std::time::Duration = std::time::Duration::from_secs(2 * 60 * 60);

/// Which rollout an update belongs to: a channel, the release it rolls and
/// the computer's batch (1 for the first).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutBatch {
    /// The channel.
    pub channel: ChannelName,
    /// The release.
    pub version: Version,
    /// The batch, from 1.
    pub batch: u8,
}

/// An agent computer on a channel, as the rollout sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelComputer {
    /// The computer.
    pub id: ComputerId,
    /// The runtime release last applied to it; `None` for its image's.
    pub runtime_version: Option<Version>,
    /// Running, awake and on a host the operator reaches: an update can
    /// start now.
    pub ready: bool,
}

/// One update of a rollout, as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutAttempt {
    /// The update's id; later attempts have larger ids.
    pub id: Uuid,
    /// The computer it updates.
    pub computer: ComputerId,
    /// The computer's batch.
    pub batch: u8,
    /// Whether it migrates the repository first.
    pub kind: RuntimeUpdateKind,
    /// `None` while it runs.
    pub outcome: Option<RuntimeUpdateOutcome>,
    /// When it reached its outcome.
    pub finished_at: Option<DateTime<Utc>>,
    /// When its fence went up.
    pub fenced_at: Option<DateTime<Utc>>,
    /// When its restarted agent reported online.
    pub back_online_at: Option<DateTime<Utc>>,
}

/// What an attempt's outcome means for the rollout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    /// The computer runs the release.
    Applied,
    /// Nothing changed; try again after a backoff.
    Retry,
    /// Something went wrong after the swap: try again after a backoff, and
    /// halt the channel when it pauses on rollback.
    Failed,
    /// The computer is held for operator recovery: storage starts nothing
    /// on it until an image upgrade clears the hold, then it is retried like
    /// [`Self::Failed`].
    Held,
    /// The repository is on the old template: migrate it with the bundle.
    NeedsMigration,
    /// The release cannot run this computer's repository: skip it.
    Excluded,
}

impl Disposition {
    /// The disposition of `outcome`.
    pub fn of(outcome: RuntimeUpdateOutcome) -> Self {
        match outcome {
            RuntimeUpdateOutcome::Applied => Self::Applied,
            RuntimeUpdateOutcome::Busy
            | RuntimeUpdateOutcome::Refused
            | RuntimeUpdateOutcome::Expired => Self::Retry,
            RuntimeUpdateOutcome::RolledBack | RuntimeUpdateOutcome::RollbackFailed => Self::Failed,
            RuntimeUpdateOutcome::NeedsOperator => Self::Held,
            RuntimeUpdateOutcome::NeedsMigration => Self::NeedsMigration,
            RuntimeUpdateOutcome::Incompatible => Self::Excluded,
        }
    }
}

/// An update to start this pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedStart {
    /// The computer.
    pub computer: ComputerId,
    /// Whether it migrates first.
    pub kind: RuntimeUpdateKind,
    /// Its batch.
    pub batch: u8,
    /// How many computers the rollout may hold through `batch`; storage
    /// refuses a computer new to the rollout beyond it.
    pub through: u32,
}

/// Where a channel's computers stand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RolloutCounts {
    /// Computers the rollout covers.
    pub computers: usize,
    /// Running the release.
    pub applied: usize,
    /// With an update running.
    pub in_flight: usize,
    /// Waiting out a backoff or operator recovery.
    pub waiting: usize,
    /// Skipped: the release cannot run them.
    pub excluded: usize,
    /// Not tried yet.
    pub unstarted: usize,
}

/// One pass's decisions for a channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RolloutPlan {
    /// Computers whose update applied but whose runtime release is not
    /// recorded yet.
    pub record_applied: Vec<ComputerId>,
    /// Pause the channel for this reason; nothing starts.
    pub halt: Option<String>,
    /// Updates to start.
    pub starts: Vec<PlannedStart>,
    /// Make the candidate the target.
    pub promote: bool,
    /// The newest batch with an attempt, 0 before the first.
    pub batch: u8,
    /// Where the computers stand.
    pub counts: RolloutCounts,
}

/// Where one computer stands in a rollout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// Runs the release.
    Done,
    /// Not tried yet.
    Unstarted,
    /// An update runs.
    InFlight,
    /// Try again once this passes.
    Waiting(DateTime<Utc>),
    /// Try again now, as `kind`.
    Due(RuntimeUpdateKind),
    /// Skipped.
    Excluded,
}

/// How long to wait after `failures` consecutive failed tries: 5 minutes,
/// doubling, at most an hour.
pub fn retry_delay(failures: u32) -> Duration {
    let doublings = failures.saturating_sub(1).min(16);
    RETRY_FIRST
        .checked_mul(1 << doublings)
        .map_or(RETRY_MAX, |delay| delay.min(RETRY_MAX))
}

/// Where a computer stands, from its attempts, oldest first.
fn standing(runs_release: bool, attempts: &[&RolloutAttempt], now: DateTime<Utc>) -> Standing {
    let Some(latest) = attempts.last() else {
        return if runs_release {
            Standing::Done
        } else {
            Standing::Unstarted
        };
    };
    let Some(outcome) = latest.outcome else {
        return Standing::InFlight;
    };
    match Disposition::of(outcome) {
        Disposition::Applied => Standing::Done,
        Disposition::Excluded => Standing::Excluded,
        // A plain update found the old template; the migrate does both.
        Disposition::NeedsMigration if latest.kind == RuntimeUpdateKind::Update => {
            Standing::Due(RuntimeUpdateKind::Migrate)
        }
        Disposition::NeedsMigration
        | Disposition::Retry
        | Disposition::Failed
        | Disposition::Held => {
            // Back off by the failed tries since the last success or
            // migration request, counting this one.
            let failures = attempts
                .iter()
                .rev()
                .take_while(|attempt| {
                    attempt.outcome.is_some_and(|outcome| {
                        matches!(
                            Disposition::of(outcome),
                            Disposition::Retry | Disposition::Failed | Disposition::Held
                        )
                    })
                })
                .count();
            let failures = u32::try_from(failures).unwrap_or(u32::MAX).max(1);
            let due = latest
                .finished_at
                .map(|finished| finished + retry_delay(failures));
            match due {
                Some(due) if due > now => Standing::Waiting(due),
                _ => Standing::Due(latest.kind),
            }
        }
    }
}

/// Whether `attempt` happened after the channel last resumed, so it may
/// halt the channel: what it paused for before does not pause it again.
fn new_evidence(attempt: &RolloutAttempt, resumed_at: Option<DateTime<Utc>>) -> bool {
    match (attempt.finished_at, resumed_at) {
        (Some(finished), Some(resumed)) => finished > resumed,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// The 95th percentile (nearest rank) of `values`, or `None` for none.
pub fn p95(mut values: Vec<i64>) -> Option<i64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let rank = (values.len() * 95).div_ceil(100);
    values.get(rank.saturating_sub(1)).copied()
}

/// Plan one pass of rolling `version` out on `channel`. `computers` are the
/// channel's agent computers and `attempts` this rollout's updates.
pub fn plan_rollout(
    channel: &ReleaseChannel,
    resumed_at: Option<DateTime<Utc>>,
    version: &Version,
    computers: &[ChannelComputer],
    attempts: &[RolloutAttempt],
    now: DateTime<Utc>,
) -> RolloutPlan {
    let mut plan = RolloutPlan::default();

    // Each computer's attempts, oldest first, and its batch: that of its
    // first attempt. Attempts of computers that left the channel are ignored.
    let mut ordered: Vec<&RolloutAttempt> = attempts.iter().collect();
    ordered.sort_by_key(|attempt| attempt.id);
    let mut members: Vec<(&ChannelComputer, Vec<&RolloutAttempt>, Standing)> = computers
        .iter()
        .map(|computer| {
            let own: Vec<&RolloutAttempt> = ordered
                .iter()
                .copied()
                .filter(|attempt| attempt.computer == computer.id)
                .collect();
            let runs_release = computer.runtime_version.as_ref() == Some(version);
            let standing = standing(runs_release, &own, now);
            (computer, own, standing)
        })
        .filter(|(computer, own, _)| {
            // A computer already on the release with no attempt of this
            // rollout is not part of it.
            computer.runtime_version.as_ref() != Some(version) || !own.is_empty()
        })
        .collect();
    members.sort_by_key(|(computer, _, _)| computer.id.as_uuid());

    for (computer, own, standing) in &members {
        let applied = own
            .last()
            .is_some_and(|attempt| attempt.outcome == Some(RuntimeUpdateOutcome::Applied));
        if applied && computer.runtime_version.as_ref() != Some(version) {
            plan.record_applied.push(computer.id);
        }
        match standing {
            Standing::Done => plan.counts.applied += 1,
            Standing::Unstarted => plan.counts.unstarted += 1,
            Standing::InFlight => plan.counts.in_flight += 1,
            Standing::Waiting(_) | Standing::Due(_) => plan.counts.waiting += 1,
            Standing::Excluded => plan.counts.excluded += 1,
        }
    }
    plan.counts.computers = members.len();

    let batch_of = |own: &[&RolloutAttempt]| own.iter().map(|attempt| attempt.batch).min();
    let current = members
        .iter()
        .filter_map(|(_, own, _)| batch_of(own))
        .max()
        .unwrap_or(0);
    plan.batch = current;

    // A rollback or a computer left for operator recovery halts the channel
    // before anything else starts, when the channel says so.
    if channel.settings.pause_on_rollback {
        let failure = members.iter().find_map(|(computer, own, _)| {
            own.iter()
                .find(|attempt| {
                    new_evidence(attempt, resumed_at)
                        && attempt.outcome.is_some_and(|outcome| {
                            matches!(
                                Disposition::of(outcome),
                                Disposition::Failed | Disposition::Held
                            )
                        })
                })
                .map(|attempt| (computer.id, attempt.outcome, attempt.batch))
        });
        if let Some((computer, outcome, batch)) = failure {
            let what = match outcome {
                Some(RuntimeUpdateOutcome::RollbackFailed) => "failed to roll back from",
                Some(RuntimeUpdateOutcome::NeedsOperator) => "needs operator recovery after",
                _ => "rolled back",
            };
            plan.halt = Some(format!("{computer} {what} {version} in batch {batch}"));
            return plan;
        }
    }

    let done = |standing: &Standing| matches!(standing, Standing::Done | Standing::Excluded);
    let complete = |batch: u8| {
        members
            .iter()
            .filter(|(_, own, _)| batch_of(own) == Some(batch))
            .all(|(_, _, standing)| done(standing))
    };

    // A finished batch's downtime: the 95th percentile, over its applied
    // updates the agent reported back from, of fence to online report.
    let mut next = current.max(1);
    if current > 0 && complete(current) {
        if let Some(limit) = channel.settings.max_unavailable {
            let unavailable: Vec<i64> = members
                .iter()
                .filter(|(_, own, _)| batch_of(own) == Some(current))
                .flat_map(|(_, own, _)| own.iter())
                .filter(|attempt| {
                    attempt.outcome == Some(RuntimeUpdateOutcome::Applied)
                        && new_evidence(attempt, resumed_at)
                })
                .filter_map(|attempt| {
                    Some((attempt.back_online_at? - attempt.fenced_at?).num_milliseconds())
                })
                .collect();
            if let Some(p95) = p95(unavailable)
                && p95 > i64::from(limit.get())
            {
                plan.halt = Some(format!(
                    "p95 unavailable {p95} ms > {limit} ms in batch {current}"
                ));
                return plan;
            }
        }
        next = current.saturating_add(1);
    }

    // The cumulative number of computers through `next`, by the plan; past
    // the plan's last batch (computers that joined later), every computer.
    let through: usize = channel
        .settings
        .batches
        .batch_sizes(members.len())
        .iter()
        .take(usize::from(next))
        .sum();
    let through_u32 = u32::try_from(through).unwrap_or(u32::MAX);
    let assigned = members.iter().filter(|(_, own, _)| !own.is_empty()).count();
    let mut slots = through.saturating_sub(assigned);

    for (computer, own, standing) in &members {
        if !computer.ready {
            continue;
        }
        match (standing, batch_of(own)) {
            (Standing::Due(kind), Some(batch)) => plan.starts.push(PlannedStart {
                computer: computer.id,
                kind: *kind,
                batch,
                through: through_u32,
            }),
            (Standing::Unstarted, None) if slots > 0 => {
                slots -= 1;
                plan.starts.push(PlannedStart {
                    computer: computer.id,
                    kind: RuntimeUpdateKind::Update,
                    batch: next,
                    through: through_u32,
                });
            }
            _ => {}
        }
    }

    let rolling_candidate = channel.candidate.as_ref() == Some(version);
    plan.promote = rolling_candidate && members.iter().all(|(_, _, standing)| done(standing));
    plan
}

#[cfg(test)]
mod test;
