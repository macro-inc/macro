//! Rolling a release channel's runtime release out to its computers, a batch
//! at a time. [`plan_rollout`] decides one pass from what storage holds: the
//! channel, its computers and the update attempts of this rollout. Nothing
//! else is kept between passes, so any replica can run the next one.
//!
//! A rollout rolls the channel's candidate, or with none its target to
//! computers that do not run it yet (a new computer keeps its image's
//! runtime until then). Each computer belongs to the batch of its first
//! attempt. A batch starts only once every computer of the batch before it
//! runs the release, was excluded or is deferred, the batch holds as many
//! computers as the plan gives it (or no running computer is left to add),
//! and its downtime stayed within the channel's limit; a busy computer is
//! retried in its own batch after a backoff, and its update is judged with
//! that batch's downtime when it lands. A sleeping (hibernated or stopped) computer is deferred:
//! it blocks no batch and no promotion, and is updated on a later pass once
//! it runs. A rollback, or a computer held for operator recovery, halts the
//! channel. When every running computer runs the candidate, or cannot, the
//! candidate becomes the target.

use chrono::{DateTime, Duration, Utc};
use semver::Version;
use uuid::Uuid;

use crate::domain::ids::ComputerId;
use crate::domain::release_channel::{ChannelName, ReleaseChannel};
use crate::domain::runtime_update::{BACK_ONLINE_WINDOW, RuntimeBundle, RuntimeUpdateOutcome};

/// The first wait before a busy or refused computer is tried again.
pub const RETRY_FIRST: Duration = Duration::minutes(5);
/// The longest wait between tries of one computer.
pub const RETRY_MAX: Duration = Duration::hours(1);
/// At most this many updates of one channel wait or run at once: the
/// runtime update pass claims one per replica at a time, and a row left
/// waiting past its deadline expires. Batches fill as updates finish.
pub const MAX_IN_FLIGHT: u32 = 4;
/// After this many consecutive refusals by the guest, a computer is skipped
/// for the release.
pub const MAX_GUEST_REFUSALS: usize = 3;
/// How long a rollout's bundle download URL is asked to be valid: longer
/// than an update's deadline. A URL signed with temporary credentials (an
/// ECS task role's) stops working when they expire, which can be sooner; the
/// guest's download then fails, and the retry is presigned afresh.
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
    /// The runtime release it runs, recorded with the outcome of the update
    /// that applied it; `None` for its image's runtime or a bundle that is
    /// no release (the CLI's). A new image clears it.
    pub runtime_version: Option<Version>,
    /// Running, awake and on a host the operator reaches: an update can
    /// start now. Otherwise it is deferred.
    pub ready: bool,
    /// Since when it is held for operator recovery, if it is: a
    /// `needs_operator` update not cleared (since it ended), or an update
    /// still unsettled 30 minutes past its deadline (since then).
    pub held_since: Option<DateTime<Utc>>,
}

/// A channel's rollout of one release, as storage serializes its starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutScope {
    /// The channel; storage reads whether it is the default under its
    /// lock.
    pub channel: ChannelName,
    /// The release it rolls.
    pub version: Version,
    /// The channel's `updated_at` as the pass read it: storage starts
    /// nothing once the channel changed since (its batches, say), so a plan
    /// made from older settings never overruns newer ones.
    pub revision: DateTime<Utc>,
}

/// An update a pass asks storage to start.
#[derive(Clone)]
pub struct RolloutStart {
    /// The computer.
    pub computer: ComputerId,
    /// Its batch.
    pub batch: u8,
    /// The bundle.
    pub bundle: RuntimeBundle,
    /// The computer's newest attempt of this rollout the plan saw (`None`
    /// for none): storage starts nothing once another exists, so a stale
    /// plan never retries past an exclusion or a backoff it did not see.
    pub after: Option<Uuid>,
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
    /// `None` while it runs.
    pub outcome: Option<RuntimeUpdateOutcome>,
    /// When it reached its outcome.
    pub finished_at: Option<DateTime<Utc>>,
    /// When its fence went up.
    pub fenced_at: Option<DateTime<Utc>>,
    /// When its restarted agent reported online.
    pub back_online_at: Option<DateTime<Utc>>,
    /// Refused by the control plane because the computer was not running
    /// at the claim (it slept between the plan and the claim): no try of
    /// the guest. Every other refusal is the guest's.
    pub deferred: bool,
    /// A later update of the same computer (another channel's, or the
    /// CLI's) applied after this one: the computer no longer runs what this
    /// one applied.
    pub superseded: bool,
}

/// What an attempt's outcome means for the rollout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    /// The computer runs the release.
    Applied,
    /// Nothing changed; try again after a backoff.
    Retry,
    /// The guest (or the control plane, for a running computer) refused it:
    /// try again after a backoff, and skip the computer
    /// after [`MAX_GUEST_REFUSALS`] in a row.
    GuestRefused,
    /// The control plane refused it because the computer was not running:
    /// not a try toward skipping it; it is deferred until it runs, then
    /// retried after a backoff.
    Deferred,
    /// Something went wrong after the swap: try again after a backoff, and
    /// halt the channel when it pauses on rollback.
    Failed,
    /// The computer is held for operator recovery: storage starts nothing
    /// on it until an image upgrade clears the hold, then it is retried like
    /// [`Self::Failed`]. While held, the channel halts.
    Held,
    /// The release cannot run this computer's repository: skip it.
    Excluded,
}

impl Disposition {
    /// The disposition of `attempt`, or `None` while it runs.
    pub fn of(attempt: &RolloutAttempt) -> Option<Self> {
        Some(match attempt.outcome? {
            RuntimeUpdateOutcome::Applied => Self::Applied,
            RuntimeUpdateOutcome::Busy | RuntimeUpdateOutcome::Expired => Self::Retry,
            RuntimeUpdateOutcome::Refused if attempt.deferred => Self::Deferred,
            RuntimeUpdateOutcome::Refused => Self::GuestRefused,
            RuntimeUpdateOutcome::RolledBack | RuntimeUpdateOutcome::RollbackFailed => Self::Failed,
            RuntimeUpdateOutcome::NeedsOperator => Self::Held,
            RuntimeUpdateOutcome::Incompatible => Self::Excluded,
        })
    }
}

/// Why a computer is skipped for a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum Exclusion {
    /// The guest said the bundle cannot run its repository.
    Incompatible,
    /// The guest refused it [`MAX_GUEST_REFUSALS`] times in a row.
    Refused,
}

/// Whether a computer's attempts of one release, oldest first, exclude it
/// from that release, and why.
pub fn exclusion(attempts: &[&RolloutAttempt]) -> Option<Exclusion> {
    let tried: Vec<Disposition> = attempts
        .iter()
        .filter_map(|attempt| Disposition::of(attempt))
        .filter(|disposition| *disposition != Disposition::Deferred)
        .collect();
    if tried.last() == Some(&Disposition::Excluded) {
        return Some(Exclusion::Incompatible);
    }
    let refusals = tried
        .iter()
        .rev()
        .take_while(|disposition| **disposition == Disposition::GuestRefused)
        .count();
    (refusals >= MAX_GUEST_REFUSALS).then_some(Exclusion::Refused)
}

/// An update to start this pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedStart {
    /// The computer.
    pub computer: ComputerId,
    /// Its batch.
    pub batch: u8,
    /// Its newest attempt of this rollout, as planned from.
    pub after: Option<Uuid>,
}

/// Where a channel's computers stand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RolloutCounts {
    /// Computers the rollout covers.
    pub computers: usize,
    /// Running the release.
    pub applied: usize,
    /// With an update waiting or running.
    pub in_flight: usize,
    /// Waiting out a backoff.
    pub waiting: usize,
    /// Skipped: the release cannot run them.
    pub excluded: usize,
    /// Asleep: updated once they run again.
    pub deferred: usize,
    /// Not tried yet.
    pub unstarted: usize,
}

/// One pass's decisions for a channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RolloutPlan {
    /// Pause the channel for this reason; nothing starts.
    pub halt: Option<String>,
    /// Applied updates whose batch's downtime this pass judged within the
    /// channel's limit: storage marks them, so the steady-state check
    /// (`rollout_pending`) stops counting them as work.
    pub judged: Vec<Uuid>,
    /// Updates to start, in this order.
    pub starts: Vec<PlannedStart>,
    /// How many computers the rollout may hold through the newest batch;
    /// storage refuses a computer new to the rollout beyond it.
    pub through: u32,
    /// Make the candidate the target.
    pub promote: bool,
    /// An applied update's agent may still report back, and the channel
    /// limits downtime: its batch is not judged yet.
    pub downtime_pending: bool,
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
    /// An update waits or runs.
    InFlight,
    /// Try again once this passes.
    Waiting(DateTime<Utc>),
    /// Try again now.
    Due,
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
    let Some(disposition) = Disposition::of(latest) else {
        return Standing::InFlight;
    };
    if exclusion(attempts).is_some() {
        return Standing::Excluded;
    }
    match disposition {
        // What the computer runs is what its applied update recorded, not
        // the attempt: another release applied since, a new image, or an
        // update whose outcome got lost all leave it off this release, and
        // it is rolled again.
        Disposition::Applied if runs_release => Standing::Done,
        Disposition::Applied => Standing::Due,
        // Unreachable: `exclusion` takes these.
        Disposition::Excluded => Standing::Excluded,
        Disposition::Retry
        | Disposition::GuestRefused
        | Disposition::Deferred
        | Disposition::Failed
        | Disposition::Held => {
            // Back off by the failed tries since the last success,
            // counting this one. A deferral backs off
            // too, so a computer that keeps sleeping through its claims
            // can't be restarted every pass.
            let failures = attempts
                .iter()
                .rev()
                .filter_map(|attempt| Disposition::of(attempt))
                .take_while(|disposition| {
                    matches!(
                        disposition,
                        Disposition::Retry
                            | Disposition::GuestRefused
                            | Disposition::Deferred
                            | Disposition::Failed
                            | Disposition::Held
                    )
                })
                .count();
            let failures = u32::try_from(failures).unwrap_or(u32::MAX).max(1);
            let due = latest
                .finished_at
                .map(|finished| finished + retry_delay(failures));
            match due {
                Some(due) if due > now => Standing::Waiting(due),
                _ => Standing::Due,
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

/// Whether `attempt` applied after the channel last resumed and its agent
/// may still report back within [`BACK_ONLINE_WINDOW`].
fn awaiting_online(
    attempt: &RolloutAttempt,
    resumed_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> bool {
    attempt.outcome == Some(RuntimeUpdateOutcome::Applied)
        && new_evidence(attempt, resumed_at)
        && attempt.fenced_at.is_some()
        && attempt.back_online_at.is_none()
        && attempt
            .finished_at
            .is_some_and(|finished| now - finished < BACK_ONLINE_WINDOW)
}

/// A finished batch's downtime, judged against the channel's limit.
enum Downtime {
    /// Within the limit, or no limit.
    Within,
    /// An applied update's agent may still report back: judge it later.
    Pending,
    /// The 95th percentile in milliseconds, over the limit.
    Over(i64),
}

/// The batch's downtime: over its applied updates, the 95th percentile of
/// fence to online report. An agent that has not reported back within
/// [`BACK_ONLINE_WINDOW`] of its update counts as down for that long.
fn downtime(
    channel: &ReleaseChannel,
    attempts: &[&RolloutAttempt],
    resumed_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Downtime {
    let Some(limit) = channel.settings.max_unavailable else {
        return Downtime::Within;
    };
    let mut unavailable = Vec::new();
    for attempt in attempts {
        let applied = attempt.outcome == Some(RuntimeUpdateOutcome::Applied)
            && new_evidence(attempt, resumed_at);
        let (true, Some(fenced_at), Some(finished_at)) =
            (applied, attempt.fenced_at, attempt.finished_at)
        else {
            continue;
        };
        match attempt.back_online_at {
            Some(back) => unavailable.push((back - fenced_at).num_milliseconds()),
            None if now - finished_at >= BACK_ONLINE_WINDOW => {
                unavailable.push(BACK_ONLINE_WINDOW.num_milliseconds());
            }
            None => return Downtime::Pending,
        }
    }
    match p95(unavailable) {
        Some(p95) if p95 > i64::from(limit.get()) => Downtime::Over(p95),
        _ => Downtime::Within,
    }
}

/// Whether `computer` became held after the channel last resumed.
fn newly_held(computer: &ChannelComputer, resumed_at: Option<DateTime<Utc>>) -> bool {
    match (computer.held_since, resumed_at) {
        (Some(since), Some(resumed)) => since > resumed,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// One computer of the rollout.
struct Member<'a> {
    computer: &'a ChannelComputer,
    attempts: Vec<&'a RolloutAttempt>,
    standing: Standing,
}

impl Member<'_> {
    /// The batch of its first attempt.
    fn batch(&self) -> Option<u8> {
        self.attempts.iter().map(|attempt| attempt.batch).min()
    }

    /// Asleep with nothing running: it blocks nothing until it runs.
    fn deferred(&self) -> bool {
        !self.computer.ready
            && matches!(
                self.standing,
                Standing::Unstarted | Standing::Waiting(_) | Standing::Due
            )
    }

    /// Blocks neither its batch nor promotion.
    fn settled(&self) -> bool {
        matches!(self.standing, Standing::Done | Standing::Excluded) || self.deferred()
    }
}

/// Plan one pass of rolling `version` out on `channel`. `computers` are the
/// channel's agent computers and `attempts` this rollout's updates.
pub fn plan_rollout(
    channel: &ReleaseChannel,
    version: &Version,
    computers: &[ChannelComputer],
    attempts: &[RolloutAttempt],
    now: DateTime<Utc>,
) -> RolloutPlan {
    let mut plan = RolloutPlan::default();
    let resumed_at = channel.resumed_at;

    // Each computer's attempts, oldest first. Attempts of computers that
    // left the channel are ignored.
    let mut ordered: Vec<&RolloutAttempt> = attempts.iter().collect();
    ordered.sort_by_key(|attempt| attempt.id);
    let mut members: Vec<Member<'_>> = computers
        .iter()
        .map(|computer| {
            let own: Vec<&RolloutAttempt> = ordered
                .iter()
                .copied()
                .filter(|attempt| attempt.computer == computer.id)
                .collect();
            let runs_release = computer.runtime_version.as_ref() == Some(version);
            // A computer held since before the channel resumed was what it
            // paused for: the operator resumed without it, so skip it.
            let standing = if computer.held_since.is_some() && !newly_held(computer, resumed_at) {
                Standing::Excluded
            } else {
                standing(runs_release, &own, now)
            };
            Member {
                computer,
                standing,
                attempts: own,
            }
        })
        .filter(|member| {
            // A computer already on the release with no attempt of this
            // rollout is not part of it.
            member.computer.runtime_version.as_ref() != Some(version) || !member.attempts.is_empty()
        })
        .collect();
    members.sort_by_key(|member| member.computer.id.as_uuid());

    for member in &members {
        let counts = &mut plan.counts;
        match member.standing {
            _ if member.deferred() => counts.deferred += 1,
            Standing::Done => counts.applied += 1,
            Standing::Unstarted => counts.unstarted += 1,
            Standing::InFlight => counts.in_flight += 1,
            Standing::Waiting(_) | Standing::Due => counts.waiting += 1,
            Standing::Excluded => counts.excluded += 1,
        }
    }
    plan.counts.computers = members.len();
    plan.downtime_pending = channel.settings.max_unavailable.is_some()
        && members
            .iter()
            .flat_map(|member| member.attempts.iter())
            .any(|attempt| awaiting_online(attempt, resumed_at, now));

    let current = members.iter().filter_map(Member::batch).max().unwrap_or(0);
    plan.batch = current;

    // A computer newly held for operator recovery halts the channel:
    // nothing can update it until an operator clears the hold or moves it
    // off the channel.
    if let Some(held) = members
        .iter()
        .find(|member| newly_held(member.computer, resumed_at))
    {
        plan.halt = Some(format!(
            "{} is held for operator recovery during {version}",
            held.computer.id
        ));
        return plan;
    }

    // A rollback halts the channel before anything else starts, when the
    // channel says so.
    if channel.settings.pause_on_rollback {
        let failure = members.iter().find_map(|member| {
            member
                .attempts
                .iter()
                .find(|attempt| {
                    new_evidence(attempt, resumed_at)
                        && Disposition::of(attempt) == Some(Disposition::Failed)
                })
                .map(|attempt| (member.computer.id, attempt.outcome, attempt.batch))
        });
        if let Some((computer, outcome, batch)) = failure {
            let what = match outcome {
                Some(RuntimeUpdateOutcome::RollbackFailed) => "failed to roll back from",
                _ => "rolled back",
            };
            plan.halt = Some(format!("{computer} {what} {version} in batch {batch}"));
            return plan;
        }
    }

    let batch_attempts = |batch: u8| -> Vec<&RolloutAttempt> {
        members
            .iter()
            .filter(|member| member.batch() == Some(batch))
            .flat_map(|member| member.attempts.iter().copied())
            .collect()
    };
    let complete = |batch: u8| {
        members
            .iter()
            .filter(|member| member.batch() == Some(batch))
            .all(Member::settled)
    };
    // The cumulative number of computers through `batch`, by the plan; past
    // the plan's last batch (computers that joined later), every computer.
    let sizes = channel.settings.batches.batch_sizes(members.len());
    let cumulative = |batch: u8| -> usize { sizes.iter().take(usize::from(batch)).sum() };
    let assigned = members
        .iter()
        .filter(|member| !member.attempts.is_empty())
        .count();
    // A batch is full once it holds its share, or once no running computer
    // is left to add (sleeping ones join a later batch when they wake).
    let addable = members
        .iter()
        .any(|member| member.standing == Standing::Unstarted && member.computer.ready);
    let full = |batch: u8| assigned >= cumulative(batch) || !addable;

    // Every finished batch is judged, the newest and any earlier one whose
    // late update (a retry after a deferral) landed since. The next batch
    // starts once the newest is full, finished and within the limit.
    let mut next = current.max(1);
    let mut newest_judged = false;
    let mut pending = false;
    for batch in 1..=current {
        if !complete(batch) || !full(batch) {
            continue;
        }
        match downtime(channel, &batch_attempts(batch), resumed_at, now) {
            Downtime::Over(p95) => {
                let limit = channel
                    .settings
                    .max_unavailable
                    .map_or(0, |limit| limit.get());
                plan.halt = Some(format!(
                    "p95 unavailable {p95} ms > {limit} ms in batch {batch}"
                ));
                return plan;
            }
            Downtime::Pending => pending = true,
            Downtime::Within => {
                if channel.settings.max_unavailable.is_some() {
                    plan.judged.extend(
                        batch_attempts(batch)
                            .into_iter()
                            .filter(|attempt| {
                                attempt.outcome == Some(RuntimeUpdateOutcome::Applied)
                                    && attempt.fenced_at.is_some()
                                    && new_evidence(attempt, resumed_at)
                            })
                            .map(|attempt| attempt.id),
                    );
                }
                if batch == current {
                    newest_judged = true;
                    next = current.saturating_add(1);
                }
            }
        }
    }
    let judged = current == 0 || (newest_judged && !pending);

    let through = cumulative(next);
    plan.through = u32::try_from(through).unwrap_or(u32::MAX);
    let mut slots = through.saturating_sub(assigned);
    let in_flight = u32::try_from(plan.counts.in_flight).unwrap_or(u32::MAX);
    let mut free = usize::try_from(MAX_IN_FLIGHT.saturating_sub(in_flight)).unwrap_or(0);

    // Retries of computers already in the rollout first, then new ones.
    for member in members.iter().filter(|member| member.computer.ready) {
        if let (Standing::Due, Some(batch)) = (member.standing, member.batch())
            && free > 0
        {
            free -= 1;
            plan.starts.push(PlannedStart {
                computer: member.computer.id,
                batch,
                after: member.attempts.last().map(|attempt| attempt.id),
            });
        }
    }
    for member in members.iter().filter(|member| member.computer.ready) {
        if member.standing == Standing::Unstarted && slots > 0 && free > 0 {
            slots -= 1;
            free -= 1;
            plan.starts.push(PlannedStart {
                computer: member.computer.id,
                batch: next,
                after: member.attempts.last().map(|attempt| attempt.id),
            });
        }
    }

    let rolling_candidate = channel.candidate.as_ref() == Some(version);
    plan.promote = rolling_candidate && judged && members.iter().all(Member::settled);
    plan
}

#[cfg(test)]
mod test;
