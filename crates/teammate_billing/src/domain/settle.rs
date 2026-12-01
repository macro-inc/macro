//! Settling a teammate's ended wakes into segments: the wall-clock union of
//! its wakes, each stretch billed once.
//!
//! A teammate works on one task at a time. A job's whole span goes to its
//! task. A reply that overlaps a job adds no time; its stretches outside any
//! job go to the standing task, and overlapping replies count once. Time a
//! person drove the teammate's computer is nobody's: the brain was held.
//!
//! So that a job always wins over a reply, a reply settles only once no job
//! that is still open started before the reply ended. Every settlement takes
//! away what is already claimed, so the order wakes end in never bills a
//! stretch twice; the segment table's exclusion constraint holds that too.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};

use super::models::{MIN_SEGMENT, Segment, SegmentTask, Stretch, Wake, WakeId};

/// What settling one teammate reads.
#[derive(Debug, Clone, Copy)]
pub struct SettleInput<'a> {
    /// The server's clock.
    pub now: DateTime<Utc>,
    /// Every wake of the teammate that is not settled yet.
    pub unsettled: &'a [Wake],
    /// The teammate's segments that overlap those wakes.
    pub claimed: &'a [Stretch],
    /// When a person drove the teammate's computer, over those wakes.
    pub held: &'a [Stretch],
}

/// A wake that ended, and the segments it claims (none when all of its time
/// was already claimed or held).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settled {
    /// The wake.
    pub wake: WakeId,
    /// Its new segments.
    pub segments: Vec<Segment>,
}

/// The wakes that can settle now, in the order they claim time.
pub fn settle(input: SettleInput<'_>) -> Vec<Settled> {
    let mut ended: Vec<(&Wake, DateTime<Utc>)> = input
        .unsettled
        .iter()
        .filter_map(|wake| wake.ended_at(input.now).map(|end| (wake, end)))
        .collect();
    // Jobs claim first, then replies; each by when it started.
    ended.sort_by_key(|(wake, _)| (!wake.is_job(), wake.first_seen_at, wake.id));

    let open_jobs: Vec<&Wake> = input
        .unsettled
        .iter()
        .filter(|wake| wake.is_job() && wake.ended_at(input.now).is_none())
        .collect();

    let mut taken: Vec<Stretch> = input.claimed.iter().chain(input.held).copied().collect();
    let mut settled = Vec::new();
    for (wake, end) in ended {
        if !wake.is_job()
            && open_jobs
                .iter()
                .any(|job| job.first_seen_at < end && job.id != wake.id)
        {
            continue;
        }
        let task = match &wake.task_id {
            Some(task_id) => SegmentTask::Job(task_id.clone()),
            None => SegmentTask::Standing,
        };
        let free = Stretch::new(wake.first_seen_at, end)
            .map(|span| span.minus(&taken))
            .unwrap_or_default();
        let segments: Vec<Segment> = free
            .into_iter()
            .flat_map(|stretch| wake.split_by_day(stretch))
            .filter(|stretch| stretch.length() >= MIN_SEGMENT)
            .map(|stretch| Segment {
                wake: wake.id,
                task: task.clone(),
                date: wake.day_of(stretch.start),
                stretch,
            })
            .collect();
        taken.extend(segments.iter().map(|segment| segment.stretch));
        settled.push(Settled {
            wake: wake.id,
            segments,
        });
    }
    settled
}
