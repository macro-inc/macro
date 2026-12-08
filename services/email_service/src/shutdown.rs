//! One shutdown budget for the pubsub worker process, derived from its ECS
//! stop timeout, so every drain ends before ECS kills the task.
use std::time::Duration;

/// `STOP_TIMEOUT_SECONDS` in `infra/stacks/email-service/pubsub_workers.ts`.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(120);
/// Event broker publishes drain after the workers stop.
pub const EVENT_BROKER_DRAIN: Duration = Duration::from_secs(10);
/// Left for process exit and the last log flush.
const EXIT_RESERVE: Duration = Duration::from_secs(5);
/// How long the workers may drain before the process moves on and exits.
pub const WORKER_DRAIN: Duration = Duration::from_secs(
    STOP_TIMEOUT.as_secs() - EVENT_BROKER_DRAIN.as_secs() - EXIT_RESERVE.as_secs(),
);
/// How long a claimed draft or command unit may finish after shutdown starts,
/// inside the worker drain so it can release its lease.
pub const UNIT_DRAIN: Duration = Duration::from_secs(90);
/// How long an in-flight SMTP submission may run after shutdown starts, inside
/// the unit drain so the unit can record its outcome.
pub const SUBMISSION_DRAIN: Duration = Duration::from_secs(85);

const _: () = assert!(
    SUBMISSION_DRAIN.as_secs() < UNIT_DRAIN.as_secs()
        && UNIT_DRAIN.as_secs() < WORKER_DRAIN.as_secs()
);
