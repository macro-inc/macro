use chrono::{NaiveDate, TimeDelta, TimeZone, Utc};
use uuid::Uuid;

use super::*;
use crate::domain::models::WAKE_IDLE_CLOSE;

fn at(hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, hour, minute, 0)
        .single()
        .unwrap()
}

fn wake(id: u128, task: Option<&str>, from: (u32, u32), to: (u32, u32), finished: bool) -> Wake {
    Wake {
        id: WakeId(Uuid::from_u128(id)),
        task_id: task.map(str::to_string),
        time_zone: None,
        first_seen_at: at(from.0, from.1),
        last_seen_at: at(to.0, to.1),
        finished_at: finished.then(|| at(to.0, to.1)),
    }
}

fn stretch(from: (u32, u32), to: (u32, u32)) -> Stretch {
    Stretch::new(at(from.0, from.1), at(to.0, to.1)).unwrap()
}

fn run(now: DateTime<Utc>, wakes: &[Wake], claimed: &[Stretch], held: &[Stretch]) -> Vec<Settled> {
    settle(SettleInput {
        now,
        unsettled: wakes,
        claimed,
        held,
    })
}

fn pieces(settled: &Settled) -> Vec<(SegmentTask, Stretch)> {
    settled
        .segments
        .iter()
        .map(|segment| (segment.task.clone(), segment.stretch))
        .collect()
}

#[test]
fn a_finished_job_bills_its_whole_span_to_its_task() {
    let job = wake(1, Some("task"), (9, 0), (10, 30), true);
    let settled = run(at(10, 31), &[job], &[], &[]);
    assert_eq!(settled.len(), 1);
    assert_eq!(
        pieces(&settled[0]),
        vec![(SegmentTask::Job("task".into()), stretch((9, 0), (10, 30)))]
    );
    assert_eq!(
        settled[0].segments[0].date,
        NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()
    );
}

#[test]
fn a_reply_during_a_job_adds_no_time_and_its_rest_goes_to_the_standing_task() {
    let job = wake(1, Some("task"), (9, 0), (10, 0), true);
    let reply = wake(2, None, (9, 45), (10, 20), true);
    let settled = run(at(11, 0), &[reply, job], &[], &[]);
    assert_eq!(settled[0].wake, WakeId(Uuid::from_u128(1)));
    assert_eq!(
        pieces(&settled[1]),
        vec![(SegmentTask::Standing, stretch((10, 0), (10, 20)))]
    );
}

#[test]
fn a_reply_waits_for_a_job_still_running_that_started_before_it_ended() {
    let job = wake(1, Some("task"), (9, 0), (10, 55), false);
    let reply = wake(2, None, (9, 30), (9, 40), true);
    let early = wake(3, None, (8, 0), (8, 10), true);
    let settled = run(at(11, 0), &[job, reply, early], &[], &[]);
    let woken: Vec<WakeId> = settled.iter().map(|settled| settled.wake).collect();
    assert_eq!(woken, vec![WakeId(Uuid::from_u128(3))]);
}

#[test]
fn overlapping_replies_count_once() {
    let first = wake(1, None, (9, 0), (9, 30), true);
    let second = wake(2, None, (9, 20), (9, 50), true);
    let settled = run(at(12, 0), &[second, first], &[], &[]);
    let total: TimeDelta = settled
        .iter()
        .flat_map(|settled| &settled.segments)
        .map(|segment| segment.stretch.length())
        .sum();
    assert_eq!(total, TimeDelta::minutes(50));
}

#[test]
fn claimed_and_held_time_is_taken_away() {
    let job = wake(1, Some("task"), (9, 0), (11, 0), true);
    let claimed = [stretch((9, 0), (9, 30))];
    let held = [stretch((10, 0), (10, 15))];
    let settled = run(at(12, 0), &[job], &claimed, &held);
    assert_eq!(
        pieces(&settled[0]),
        vec![
            (SegmentTask::Job("task".into()), stretch((9, 30), (10, 0))),
            (SegmentTask::Job("task".into()), stretch((10, 15), (11, 0))),
        ]
    );
}

#[test]
fn a_wake_fully_claimed_settles_with_no_segments() {
    let reply = wake(1, None, (9, 0), (9, 10), true);
    let settled = run(at(12, 0), &[reply], &[stretch((8, 0), (10, 0))], &[]);
    assert_eq!(settled.len(), 1);
    assert!(settled[0].segments.is_empty());
}

#[test]
fn a_wake_still_working_does_not_settle() {
    let reply = wake(1, None, (9, 0), (11, 50), false);
    assert!(run(at(12, 0), &[reply], &[], &[]).is_empty());
    let idle = run(
        at(11, 50) + WAKE_IDLE_CLOSE,
        &[wake(1, None, (9, 0), (11, 50), false)],
        &[],
        &[],
    );
    assert_eq!(
        pieces(&idle[0]),
        vec![(SegmentTask::Standing, stretch((9, 0), (11, 50)))]
    );
}

#[test]
fn time_is_cut_at_the_owners_midnight() {
    let mut job = wake(1, Some("task"), (4, 0), (6, 0), true);
    // 05:00 UTC is midnight in New York on that day.
    job.time_zone = Some(chrono_tz::America::New_York);
    let settled = run(at(7, 0), &[job], &[], &[]);
    let days: Vec<(NaiveDate, Stretch)> = settled[0]
        .segments
        .iter()
        .map(|segment| (segment.date, segment.stretch))
        .collect();
    assert_eq!(
        days,
        vec![
            (
                NaiveDate::from_ymd_opt(2026, 11, 19).unwrap(),
                stretch((4, 0), (5, 0))
            ),
            (
                NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
                stretch((5, 0), (6, 0))
            ),
        ]
    );
}

#[test]
fn a_few_seconds_past_a_job_bill_nothing() {
    let job = wake(1, Some("task"), (9, 0), (10, 0), true);
    let mut reply = wake(2, None, (9, 50), (10, 0), true);
    reply.last_seen_at = at(10, 0) + TimeDelta::seconds(20);
    reply.finished_at = Some(reply.last_seen_at);
    let settled = run(at(11, 0), &[job, reply], &[], &[]);
    assert!(settled[1].segments.is_empty());
}
