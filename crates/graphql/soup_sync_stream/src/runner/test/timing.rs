//! Page timeouts, the stream deadline, waiting for a turn, and the user's
//! page-time budget.

use super::*;
use crate::turns::{PageTurn, PageTurns, StreamTurns};

/// Answers every page with `page` after `delays` in turn (the last delay
/// repeats), on tokio's clock, and counts the pages charged.
struct DelayedExecutor {
    delays: Mutex<VecDeque<Duration>>,
    page: Value,
    charges: Arc<Mutex<u32>>,
}

impl PageExecutor for DelayedExecutor {
    type Error = FakeError;
    type Turn = ();

    async fn turn(&self) {}

    async fn execute(
        &self,
        _request: Request,
        _budget: PageBudget,
        _room: LaneRoom,
    ) -> Result<Value, FakeError> {
        let delay = {
            let mut delays = self.delays.lock().unwrap();
            if delays.len() > 1 {
                delays.pop_front().unwrap()
            } else {
                delays[0]
            }
        };
        tokio::time::sleep(delay).await;
        Ok(self.page.clone())
    }

    async fn charge(&self, _turn: ()) -> PageCharge {
        *self.charges.lock().unwrap() += 1;
        PageCharge::Charged
    }
}

#[tokio::test(start_paused = true)]
async fn a_page_past_its_timeout_fails_its_lane_and_the_next_lane_runs() {
    let charges = Arc::new(Mutex::new(0));
    let executor = DelayedExecutor {
        delays: Mutex::new(vec![PAGE_TIMEOUT + Duration::from_secs(1), Duration::ZERO].into()),
        page: json!({ "data": { "user": { "soup": { "items": [{ "id": "1" }], "nextCursor": null } } } }),
        charges: Arc::clone(&charges),
    };
    let plan = test_plan(vec![soup_lane("tasks"), soup_lane("channels")]);

    let frames = run(plan, executor).await;

    assert_eq!(
        frames[0],
        Frame::LaneError {
            lane: LaneId::try_from("tasks".to_owned()).unwrap(),
            message: "page timed out".to_owned(),
        }
    );
    assert!(matches!(&frames[1], Frame::Page { lane, .. } if lane.as_str() == "channels"));
    assert!(matches!(&frames[2], Frame::LaneDone { lane, .. } if lane.as_str() == "channels"));
    assert_eq!(
        frames[3],
        Frame::End {
            reason: EndReason::Complete,
        }
    );
    // The page that timed out is charged once, like the one that finished.
    assert_eq!(*charges.lock().unwrap(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_stream_past_its_deadline_ends_with_the_resume_point_saved() {
    // Each page takes 40 s (under the page timeout): pages 0 to 7 start
    // before the 5-minute deadline, and page 8 would start after it.
    let executor = DelayedExecutor {
        delays: Mutex::new(vec![Duration::from_secs(40)].into()),
        page: json!({ "data": { "user": { "soup": { "items": [{ "id": "1" }], "nextCursor": "next" } } } }),
        charges: Arc::default(),
    };
    let plan = test_plan(vec![soup_lane("tasks")]);

    let frames = run(plan, executor).await;

    assert_eq!(frames.len(), 9);
    assert!(matches!(
        &frames[7],
        Frame::Page { page: 7, resume: Some(next), .. }
            if Some(next.clone()) == resume("next", 8)
    ));
    assert_eq!(
        frames[8],
        Frame::End {
            reason: EndReason::Deadline,
        }
    );
}

/// Answers every page with an empty last page, once it gets its turn.
struct QueuedExecutor {
    turns: StreamTurns<&'static str>,
}

impl PageExecutor for QueuedExecutor {
    type Error = FakeError;
    type Turn = PageTurn<&'static str>;

    fn turn(&self) -> impl Future<Output = Self::Turn> + Send {
        self.turns.next()
    }

    async fn execute(
        &self,
        _request: Request,
        _budget: PageBudget,
        _room: LaneRoom,
    ) -> Result<Value, FakeError> {
        Ok(json!({ "data": { "user": { "soup": { "items": [], "nextCursor": null } } } }))
    }

    async fn charge(&self, turn: Self::Turn) -> PageCharge {
        drop(turn);
        PageCharge::Charged
    }
}

fn one_lane_plan() -> SyncPlan {
    test_plan(vec![soup_lane("tasks")])
}

#[tokio::test(start_paused = true)]
async fn a_stream_sends_waiting_until_its_turn_and_the_wait_is_not_page_time() {
    let turns = PageTurns::new(1);
    let running = turns.stream("other").next().await;
    let executor = QueuedExecutor {
        turns: turns.stream("queued"),
    };

    let mut frames = Box::pin(frames(one_lane_plan(), executor));

    // Six intervals: longer than a page may run.
    for _ in 0..6 {
        assert_eq!(frames.next().await, Some(Frame::Waiting));
    }
    drop(running);
    assert!(matches!(frames.next().await, Some(Frame::Lane { .. })));
    assert!(matches!(
        frames.next().await,
        Some(Frame::Page { page: 0, .. })
    ));
    assert!(matches!(frames.next().await, Some(Frame::LaneDone { .. })));
}

#[tokio::test(start_paused = true)]
async fn a_stream_that_ends_waiting_counts_that_wait() {
    let (spans, _guard) = super::telemetry::SpanFields::install();
    let turns = PageTurns::new(1);
    let _running = turns.stream("other").next().await;
    let executor = QueuedExecutor {
        turns: turns.stream("queued"),
    };

    run(one_lane_plan(), executor).await;

    // It waited from its start to its deadline.
    assert_eq!(
        spans.stream("sync.wait_ms"),
        Some(STREAM_DEADLINE.as_millis().to_string())
    );
}

#[tokio::test(start_paused = true)]
async fn a_stream_the_client_leaves_while_it_waits_counts_that_wait() {
    let (spans, _guard) = super::telemetry::SpanFields::install();
    let turns = PageTurns::new(1);
    let _running = turns.stream("other").next().await;
    let executor = QueuedExecutor {
        turns: turns.stream("queued"),
    };
    let mut frames = Box::pin(frames(one_lane_plan(), executor));
    assert_eq!(frames.next().await, Some(Frame::Waiting));
    tokio::time::advance(Duration::from_secs(3)).await;

    drop(frames);

    assert_eq!(
        spans.stream("sync.wait_ms"),
        Some(
            (WAITING_INTERVAL + Duration::from_secs(3))
                .as_millis()
                .to_string()
        )
    );
}

#[tokio::test(start_paused = true)]
async fn a_stream_still_waiting_at_its_deadline_ends_with_deadline() {
    let turns = PageTurns::new(1);
    let _running = turns.stream("other").next().await;
    let executor = QueuedExecutor {
        turns: turns.stream("queued"),
    };

    let mut frames = run(one_lane_plan(), executor).await;

    assert_eq!(
        frames.pop(),
        Some(Frame::End {
            reason: EndReason::Deadline,
        })
    );
    assert_eq!(frames.len(), 30);
    assert!(frames.iter().all(|frame| *frame == Frame::Waiting));
}

/// Runs a [`ScriptedExecutor`]'s pages until its budget allows no more.
#[derive(Clone)]
struct BudgetedExecutor {
    inner: ScriptedExecutor,
    /// Pages the budget allows; the charge for the last one fails.
    pages_allowed: Arc<Mutex<u32>>,
    charged: Arc<Mutex<u32>>,
}

impl PageExecutor for BudgetedExecutor {
    type Error = FakeError;
    type Turn = ();

    async fn turn(&self) {}

    async fn execute(
        &self,
        request: Request,
        budget: PageBudget,
        room: LaneRoom,
    ) -> Result<Value, FakeError> {
        self.inner.execute(request, budget, room).await
    }

    async fn charge(&self, _turn: ()) -> PageCharge {
        *self.charged.lock().unwrap() += 1;
        let mut allowed = self.pages_allowed.lock().unwrap();
        *allowed = allowed.saturating_sub(1);
        if *allowed > 0 {
            PageCharge::Charged
        } else {
            PageCharge::Spent
        }
    }
}

#[tokio::test]
async fn a_stream_ends_with_deadline_once_the_users_budget_runs_out() {
    let page = |cursor: &str| {
        Ok(
            json!({ "data": { "user": { "id": "u", "soup": { "items": [{ "id": cursor }], "nextCursor": cursor } } } }),
        )
    };
    let executor = BudgetedExecutor {
        inner: ScriptedExecutor::new(vec![page("c1"), page("c2"), page("c3")]),
        pages_allowed: Arc::new(Mutex::new(2)),
        charged: Arc::default(),
    };
    let plan = test_plan(vec![LaneDraft {
        variables: object(json!({ "input": { "initial": { "limit": 1 } } })),
        ..soup_lane("tasks")
    }]);

    let frames = run(plan, executor.clone()).await;

    // Both pages the budget paid for are sent, each with its resume point;
    // the stream then ends as at its deadline, and the lane resumes later.
    let pages = frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::Page { resume, .. } => Some(resume.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(pages, vec![resume("c1", 1), resume("c2", 2)]);
    assert_eq!(
        frames.last(),
        Some(&Frame::End {
            reason: EndReason::Deadline
        })
    );
    assert_eq!(*executor.charged.lock().unwrap(), 2);
    assert_eq!(executor.inner.calls().len(), 2);
}
