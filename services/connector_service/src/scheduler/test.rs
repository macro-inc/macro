use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use connector_core::model::Error;
use tokio::sync::mpsc;

use super::*;

const INTERVAL: Duration = Duration::from_secs(10);

/// A job whose rounds take `round_takes`, fail as `outcomes` says (then
/// succeed), and report each finished round with how many were in flight.
struct FakeJob {
    round_takes: Duration,
    outcomes: Mutex<Vec<Result<usize>>>,
    in_flight: AtomicUsize,
    finished: mpsc::UnboundedSender<(usize, Result<usize>)>,
}

impl FakeJob {
    fn new(
        round_takes: Duration,
        outcomes: Vec<Result<usize>>,
    ) -> (FakeJob, mpsc::UnboundedReceiver<(usize, Result<usize>)>) {
        let (finished, rounds) = mpsc::unbounded_channel();
        let job = FakeJob {
            round_takes,
            outcomes: Mutex::new(outcomes.into_iter().rev().collect()),
            in_flight: AtomicUsize::new(0),
            finished,
        };
        (job, rounds)
    }
}

impl Job for FakeJob {
    const NAME: &'static str = "fake";

    async fn run_round(&self) -> Result<usize> {
        let in_flight = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        tokio::time::sleep(self.round_takes).await;
        self.in_flight.fetch_sub(1, Ordering::SeqCst);

        let outcome = self
            .outcomes
            .lock()
            .expect("outcomes lock")
            .pop()
            .unwrap_or(Ok(1));
        // The receiver lives as long as the test that reads it.
        let _ = self.finished.send((in_flight, outcome.clone()));
        outcome
    }
}

async fn next(
    rounds: &mut mpsc::UnboundedReceiver<(usize, Result<usize>)>,
) -> (usize, Result<usize>) {
    rounds.recv().await.expect("the job keeps running")
}

/// Rounds three times longer than the interval still run one at a time,
/// back to back.
#[tokio::test(start_paused = true)]
async fn a_slow_round_never_overlaps_the_next() {
    let (job, mut rounds) = FakeJob::new(INTERVAL * 3, Vec::new());
    let tracker = TaskTracker::new();
    let cancel = CancellationToken::new();
    let started = tokio::time::Instant::now();
    spawn(&tracker, cancel.clone(), INTERVAL, job);

    for _ in 0..4 {
        let (in_flight, outcome) = next(&mut rounds).await;
        assert_eq!(in_flight, 1, "a round overlapped another");
        assert_eq!(outcome, Ok(1));
    }
    // Four rounds of 30 s, back to back: no burst of missed ticks.
    assert_eq!(started.elapsed(), INTERVAL * 12);

    cancel.cancel();
    tracker.close();
    tracker.wait().await;
}

/// A failing round is logged and the job goes on with the next.
#[tokio::test(start_paused = true)]
async fn the_job_continues_after_a_failed_round() {
    let (job, mut rounds) = FakeJob::new(
        Duration::from_secs(1),
        vec![Err(Error::Unavailable), Err(Error::Unavailable), Ok(7)],
    );
    let tracker = TaskTracker::new();
    let cancel = CancellationToken::new();
    spawn(&tracker, cancel.clone(), INTERVAL, job);

    assert_eq!(next(&mut rounds).await.1, Err(Error::Unavailable));
    assert_eq!(next(&mut rounds).await.1, Err(Error::Unavailable));
    assert_eq!(next(&mut rounds).await.1, Ok(7));
    assert_eq!(next(&mut rounds).await.1, Ok(1));

    cancel.cancel();
    tracker.close();
    tracker.wait().await;
}

/// Cancellation stops the job; a round in progress finishes first.
#[tokio::test(start_paused = true)]
async fn cancellation_stops_the_job_after_its_round() {
    let (job, mut rounds) = FakeJob::new(INTERVAL, Vec::new());
    let tracker = TaskTracker::new();
    let cancel = CancellationToken::new();
    spawn(&tracker, cancel.clone(), INTERVAL, job);

    // Let the first round start, then cancel while it is in progress.
    tokio::time::sleep(INTERVAL / 2).await;
    cancel.cancel();
    tracker.close();
    tracker.wait().await;

    assert_eq!(rounds.recv().await.map(|(_, outcome)| outcome), Some(Ok(1)));
    assert!(
        rounds.recv().await.is_none(),
        "a round ran after cancellation"
    );
}
