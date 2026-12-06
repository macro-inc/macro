//! Rolling a release channel's runtime release out to its computers, a batch
//! at a time. [`plan_rollout`] decides one pass from what storage holds: the
//! channel, its computers and the update attempts of this rollout. Nothing
//! else is kept between passes, so any replica can run the next one.
//!
//! A rollout rolls the channel's candidate, or with none its target to
//! computers that do not run it yet (a new computer first installs the
//! desired runtime, which the rollout then records as the guest answers an
//! update to the runtime it already runs). Each computer belongs to the batch of its first
//! attempt. A batch starts only once every computer of the batch before it
//! runs the release, was excluded or is deferred, the batch holds as many
//! computers as the plan gives it (or no running computer is left to add);
//! an applied update is healthy by the guest updater's own receipt (the new
//! runtime started and its chat answered before it reported `applied`), so
//! no other signal gates a batch. A busy computer is retried in its own
//! batch after a backoff. A sleeping (hibernated or stopped) computer is
//! deferred: it blocks no batch and no promotion, and is updated on a later
//! pass once it runs. A rollback (when the channel pauses on rollback) or a
//! computer held for operator recovery halts the channel. When every running
//! computer runs the candidate, or cannot, the candidate becomes the
//! target. A channel that follows the newest release of its major takes
//! that release as its candidate first (`ReleaseRollout::follow_newest`).
//! The channel's `max_unavailable` setting is not acted on yet.

use chrono::{DateTime, Duration, Utc};
use semver::Version;
use uuid::Uuid;

use crate::domain::ids::ComputerId;
use crate::domain::release_channel::{ChannelName, ReleaseChannel};
use crate::domain::runtime_release::RuntimeRelease;
use crate::domain::runtime_update::{
    BundleIdentity, RunningRuntime, RuntimeBundle, RuntimeUpdateOutcome,
};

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
    /// What it runs, recorded with the applied install or update that put
    /// it there; `None` when unknown (a new image, a failed rollback, or an
    /// update whose outcome got lost).
    pub running: Option<RunningRuntime>,
    /// Running and awake. Otherwise it is deferred: it blocks no batch and
    /// no promotion until it runs again.
    pub ready: bool,
    /// On a host this pass's control plane drives, so its update can start
    /// from here. An awake computer on another control plane's host is not
    /// deferred: it still blocks its batch and promotion until it runs the
    /// release.
    pub driven: bool,
    /// Since when it is held for operator recovery, if it is: a
    /// `needs_operator` update not cleared (since it ended), or an update
    /// still unsettled 30 minutes past its deadline (since then).
    pub held_since: Option<DateTime<Utc>>,
    /// Its guest is running a runtime command (`runtime.install`, or a
    /// `runtime.update` from anywhere) that has neither an outcome nor a
    /// passed deadline. Unless that is this rollout's own update, the
    /// rollout skips it this pass and counts nothing for it: what it runs is
    /// about to change.
    pub guest_busy: bool,
    /// Its daemon is connected. One running and awake without it cannot take
    /// an update: unless the rollout's own update is in flight on it, the
    /// rollout skips it this pass and counts nothing for it.
    pub daemon_connected: bool,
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
    /// It ended before the computer's current image arrived. A guest refusal
    /// then was the old image's runtime, so it does not count toward
    /// [`MAX_GUEST_REFUSALS`].
    pub before_image: bool,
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
    /// The control plane refused it because the computer was not running,
    /// or an operator abandoned it before its guest started it: not a try
    /// toward skipping it; it is deferred until it runs, then retried after
    /// a backoff.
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
            RuntimeUpdateOutcome::Abandoned => Self::Deferred,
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
/// from that release, and why. Refusals before its current image don't count.
pub fn exclusion(attempts: &[&RolloutAttempt]) -> Option<Exclusion> {
    let tried: Vec<Disposition> = attempts
        .iter()
        .filter_map(|attempt| Disposition::of(attempt))
        .filter(|disposition| *disposition != Disposition::Deferred)
        .collect();
    if tried.last() == Some(&Disposition::Excluded) {
        return Some(Exclusion::Incompatible);
    }
    // Only this image's runtime refusing counts: a new image boots its own
    // runtime, which gets its own tries.
    let refusals = attempts
        .iter()
        .filter(|attempt| {
            Disposition::of(attempt).is_some_and(|disposition| disposition != Disposition::Deferred)
        })
        .rev()
        .take_while(|attempt| {
            !attempt.before_image && Disposition::of(attempt) == Some(Disposition::GuestRefused)
        })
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
    /// Left out this pass: their guest is running another runtime command.
    pub guest_busy: usize,
    /// Left out this pass: running and awake, but their daemon is not
    /// connected.
    pub daemon_disconnected: usize,
}

/// One pass's decisions for a channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RolloutPlan {
    /// Pause the channel for this reason; nothing starts.
    pub halt: Option<String>,
    /// Updates to start, in this order.
    pub starts: Vec<PlannedStart>,
    /// How many computers the rollout may hold through the newest batch;
    /// storage refuses a computer new to the rollout beyond it.
    pub through: u32,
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
    // A new image boots its own runtime: what the old one did with this
    // release no longer counts, toward a skip or a backoff.
    let attempts: Vec<&RolloutAttempt> = attempts
        .iter()
        .copied()
        .filter(|attempt| !attempt.before_image)
        .collect();
    let attempts = attempts.as_slice();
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
    // It runs the release whatever its last try said: one refused while its
    // first install was landing, or busy while an operator's update applied
    // it, needs no retry.
    if runs_release {
        return Standing::Done;
    }
    if exclusion(attempts).is_some() {
        return Standing::Excluded;
    }
    match disposition {
        // What the computer runs is what its applied update recorded, not
        // the attempt: another release applied since, a new image, or an
        // update whose outcome got lost all leave it off this release, and
        // it is rolled again.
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

/// Whether `computer` runs `bundle`: by what it runs, never by a release
/// name, so an operator's bundle that is the release counts too.
fn runs(computer: &ChannelComputer, bundle: &BundleIdentity) -> bool {
    computer
        .running
        .as_ref()
        .is_some_and(|running| running.bundle == *bundle)
}

/// Plan one pass of rolling `release` out on `channel`. `computers` are the
/// channel's agent computers and `attempts` this rollout's updates.
pub fn plan_rollout(
    channel: &ReleaseChannel,
    release: &RuntimeRelease,
    computers: &[ChannelComputer],
    attempts: &[RolloutAttempt],
    now: DateTime<Utc>,
) -> RolloutPlan {
    let version = release.version();
    let bundle = release.identity();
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
            let runs_release = runs(computer, &bundle);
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
            !runs(member.computer, &bundle) || !member.attempts.is_empty()
        })
        .collect();
    // One whose guest is mid-install or mid-update (not this rollout's) sits
    // this pass out, counted toward nothing: another update would only race it.
    let before = members.len();
    members.retain(|member| !member.computer.guest_busy || member.standing == Standing::InFlight);
    plan.counts.guest_busy = before - members.len();
    // One awake whose daemon is gone could not take an update: it would sit
    // unsettled to its deadline. It sits the pass out the same way.
    let before = members.len();
    members.retain(|member| {
        !member.computer.ready
            || member.computer.daemon_connected
            || member.standing == Standing::InFlight
    });
    plan.counts.daemon_disconnected = before - members.len();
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

    // The next batch starts once the newest is full and finished.
    let newest_passed = current > 0 && complete(current) && full(current);
    let next = if newest_passed {
        current.saturating_add(1)
    } else {
        current.max(1)
    };
    let judged = current == 0 || newest_passed;

    let through = cumulative(next);
    plan.through = u32::try_from(through).unwrap_or(u32::MAX);
    let mut slots = through.saturating_sub(assigned);
    let in_flight = u32::try_from(plan.counts.in_flight).unwrap_or(u32::MAX);
    let mut free = usize::try_from(MAX_IN_FLIGHT.saturating_sub(in_flight)).unwrap_or(0);

    // Retries of computers already in the rollout first, then new ones.
    let startable = |member: &&Member<'_>| member.computer.ready && member.computer.driven;
    for member in members.iter().filter(startable) {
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
    for member in members.iter().filter(startable) {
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
