use std::collections::VecDeque;
use std::time::{Duration, Instant};

use proptest::prelude::*;

use super::*;

const TIMEOUT: Duration = Duration::from_secs(15 * 60);

fn at(start: Instant, after: Duration) -> Context {
    Context {
        now: start + after,
        idle_timeout: TIMEOUT,
    }
}

#[test]
fn a_new_worker_waits_one_timeout_for_its_first_command() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    assert_eq!(
        state,
        WorkerState {
            phase: Phase::Idle {
                deadline: start + TIMEOUT
            },
            attempts: 0,
            backoffs: 0,
            deleted: false,
        }
    );
    assert_eq!(state.next_deadline(), Some(start + TIMEOUT));
}

#[test]
fn a_command_runs_and_its_caller_hears_back_before_the_next_wait() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    let (state, effects) =
        transition(&state, &Input::Command, &at(start, Duration::from_secs(5))).unwrap();
    assert_eq!(
        (state.phase, effects),
        (Phase::Running, vec![Effect::Execute])
    );
    let (state, effects) = transition(
        &state,
        &Input::Ran { deleted: false },
        &at(start, Duration::from_secs(9)),
    )
    .unwrap();
    assert_eq!(
        (state.phase, effects),
        (
            Phase::Idle {
                deadline: start + Duration::from_secs(9) + TIMEOUT
            },
            vec![Effect::Reply]
        )
    );
}

#[test]
fn a_tick_before_the_deadline_changes_nothing() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    assert_eq!(
        transition(&state, &Input::Tick, &at(start, Duration::from_secs(1))),
        Ok((state, vec![]))
    );
}

#[test]
fn a_released_session_retires_its_worker() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    let (state, effects) = transition(&state, &Input::Tick, &at(start, TIMEOUT)).unwrap();
    assert_eq!(effects, vec![Effect::ReleaseIdle { attempt: 0 }]);
    let (state, effects) = transition(
        &state,
        &Input::Released(IdleRelease::Released),
        &at(start, TIMEOUT),
    )
    .unwrap();
    assert_eq!(effects, vec![Effect::TryRetire]);
    let (state, effects) = transition(
        &state,
        &Input::Retired { removed: true },
        &at(start, TIMEOUT),
    )
    .unwrap();
    assert_eq!((state.phase, effects), (Phase::Exited, vec![Effect::Exit]));
}

#[test]
fn another_runtimes_session_retires_without_asking_the_retry_flag() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    let (state, _) = transition(&state, &Input::Tick, &at(start, TIMEOUT)).unwrap();
    let (_, effects) = transition(
        &state,
        &Input::Released(IdleRelease::OtherRuntime),
        &at(start, TIMEOUT),
    )
    .unwrap();
    assert_eq!(effects, vec![Effect::TryRetire]);
}

#[test]
fn a_session_whose_log_rebuilds_differently_backs_off_to_sixteen_timeouts() {
    let start = Instant::now();
    let mut now = Duration::ZERO;
    let mut state = WorkerState::start(&at(start, now));
    let mut waits = Vec::new();
    for _ in 0..5 {
        let deadline = state.next_deadline().unwrap();
        now = deadline - start;
        (state, _) = transition(&state, &Input::Tick, &at(start, now)).unwrap();
        (state, _) = transition(
            &state,
            &Input::Released(IdleRelease::NotLossless),
            &at(start, now),
        )
        .unwrap();
        (state, _) = transition(
            &state,
            &Input::RetryPolicy { retries: true },
            &at(start, now),
        )
        .unwrap();
        waits.push(state.next_deadline().unwrap() - (start + now));
    }
    assert_eq!(
        waits,
        vec![
            TIMEOUT * 2,
            TIMEOUT * 4,
            TIMEOUT * 16,
            TIMEOUT * 16,
            TIMEOUT * 16
        ]
    );
    assert_eq!((state.attempts, state.backoffs), (5, 5));
}

#[test]
fn a_busy_session_is_tried_again_at_the_plain_timeout() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    let (state, _) = transition(&state, &Input::Tick, &at(start, TIMEOUT)).unwrap();
    let (state, effects) = transition(
        &state,
        &Input::Released(IdleRelease::Busy),
        &at(start, TIMEOUT),
    )
    .unwrap();
    assert_eq!(effects, vec![Effect::AskRetryPolicy]);
    let (state, effects) = transition(
        &state,
        &Input::RetryPolicy { retries: true },
        &at(start, TIMEOUT),
    )
    .unwrap();
    assert_eq!(
        (state, effects),
        (
            WorkerState {
                phase: Phase::Idle {
                    deadline: start + TIMEOUT * 2
                },
                attempts: 1,
                backoffs: 0,
                deleted: false,
            },
            vec![]
        )
    );
}

#[test]
fn the_kill_switch_retires_a_held_session_after_one_try() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    let (state, _) = transition(&state, &Input::Tick, &at(start, TIMEOUT)).unwrap();
    let (state, _) = transition(
        &state,
        &Input::Released(IdleRelease::NotQuiet),
        &at(start, TIMEOUT),
    )
    .unwrap();
    let (_, effects) = transition(
        &state,
        &Input::RetryPolicy { retries: false },
        &at(start, TIMEOUT),
    )
    .unwrap();
    assert_eq!(effects, vec![Effect::TryRetire]);
}

#[test]
fn a_command_resets_the_backoff() {
    let start = Instant::now();
    let state = WorkerState {
        phase: Phase::Idle {
            deadline: start + TIMEOUT * 16,
        },
        attempts: 4,
        backoffs: 3,
        deleted: false,
    };
    let (state, _) = transition(&state, &Input::Command, &at(start, TIMEOUT)).unwrap();
    assert_eq!((state.attempts, state.backoffs), (0, 0));
}

#[test]
fn a_delete_retires_its_worker_before_its_caller_hears_back() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    let (state, _) = transition(&state, &Input::Command, &at(start, Duration::ZERO)).unwrap();
    let (state, effects) = transition(
        &state,
        &Input::Ran { deleted: true },
        &at(start, Duration::ZERO),
    )
    .unwrap();
    assert_eq!(effects, vec![Effect::TryRetire]);
    let (state, effects) = transition(
        &state,
        &Input::Retired { removed: true },
        &at(start, Duration::ZERO),
    )
    .unwrap();
    assert_eq!(
        (state.phase, effects),
        (Phase::Exited, vec![Effect::Reply, Effect::Exit])
    );
}

#[test]
fn a_command_queued_behind_a_delete_runs_and_retires_right_after() {
    let start = Instant::now();
    let state = WorkerState {
        phase: Phase::Retiring { reply: true },
        attempts: 0,
        backoffs: 0,
        deleted: true,
    };
    let (state, effects) = transition(
        &state,
        &Input::Retired { removed: false },
        &at(start, Duration::ZERO),
    )
    .unwrap();
    assert_eq!(effects, vec![Effect::Reply]);
    let (state, _) = transition(&state, &Input::Command, &at(start, Duration::ZERO)).unwrap();
    let (_, effects) = transition(
        &state,
        &Input::Ran { deleted: false },
        &at(start, Duration::ZERO),
    )
    .unwrap();
    assert_eq!(effects, vec![Effect::TryRetire]);
}

#[test]
fn a_command_that_never_ran_is_answered_without_retiring() {
    let start = Instant::now();
    let state = WorkerState {
        phase: Phase::Running,
        attempts: 0,
        backoffs: 0,
        deleted: true,
    };
    let (state, effects) = transition(&state, &Input::NotRun, &at(start, Duration::ZERO)).unwrap();
    assert_eq!(effects, vec![Effect::Reply]);
    assert!(state.next_deadline().is_some());
}

#[test]
fn a_command_racing_the_retire_keeps_the_worker() {
    let start = Instant::now();
    let state = WorkerState {
        phase: Phase::Retiring { reply: false },
        attempts: 2,
        backoffs: 1,
        deleted: false,
    };
    let (state, effects) = transition(
        &state,
        &Input::Retired { removed: false },
        &at(start, TIMEOUT),
    )
    .unwrap();
    assert_eq!(
        (state.phase, effects),
        (
            Phase::Idle {
                deadline: start + TIMEOUT + TIMEOUT * 2
            },
            vec![]
        )
    );
}

#[test]
fn a_closed_channel_exits_the_worker() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    let (state, effects) =
        transition(&state, &Input::ChannelClosed, &at(start, Duration::ZERO)).unwrap();
    assert_eq!((state.phase, effects), (Phase::Exited, vec![Effect::Exit]));
}

#[test]
fn an_input_the_phase_never_asked_for_is_a_shell_bug() {
    let start = Instant::now();
    let state = WorkerState::start(&at(start, Duration::ZERO));
    assert_eq!(
        transition(
            &state,
            &Input::Retired { removed: true },
            &at(start, Duration::ZERO)
        ),
        Err(Unexpected {
            phase: state.phase,
            input: Input::Retired { removed: true },
        })
    );
}

// Deterministic simulation: the machine against a scripted world on a
// virtual clock, with the shell's answers modelled. Checks the invariants
// after every step.

#[derive(Debug, Clone)]
struct World {
    /// Gaps between command arrivals, and whether each is a delete.
    commands: Vec<(Duration, bool)>,
    /// Release outcomes, used in order, cycling.
    releases: Vec<IdleRelease>,
    retries: bool,
    /// The channel closes once the commands run out.
    closes: bool,
}

fn any_release() -> impl Strategy<Value = IdleRelease> {
    prop_oneof![
        Just(IdleRelease::Released),
        Just(IdleRelease::NotQuiet),
        Just(IdleRelease::NotLossless),
        Just(IdleRelease::OtherRuntime),
        Just(IdleRelease::Busy),
        Just(IdleRelease::NotAttached),
        Just(IdleRelease::Failed),
    ]
}

fn any_world() -> impl Strategy<Value = World> {
    (
        proptest::collection::vec((0u64..(3 * 60 * 60), prop::bool::weighted(0.05)), 0..40),
        proptest::collection::vec(any_release(), 1..20),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(commands, releases, retries, closes)| World {
            commands: commands
                .into_iter()
                .map(|(seconds, deletes)| (Duration::from_secs(seconds), deletes))
                .collect(),
            releases,
            retries,
            closes,
        })
}

#[derive(Debug, PartialEq, Eq)]
struct Run {
    steps: Vec<(Input, Vec<Effect>)>,
    executed: usize,
    replied: usize,
    exited: bool,
}

const MAX_STEPS: usize = 10_000;

fn simulate(world: &World) -> Run {
    let start = Instant::now();
    let mut now = start;
    let mut arrivals: VecDeque<(Instant, bool)> = world
        .commands
        .iter()
        .scan(start, |at, &(gap, deletes)| {
            *at += gap;
            Some((*at, deletes))
        })
        .collect();
    let mut releases = world.releases.iter().copied().cycle();
    let context = |now| Context {
        now,
        idle_timeout: TIMEOUT,
    };
    let mut state = WorkerState::start(&context(now));
    let mut effects: VecDeque<Effect> = VecDeque::new();
    let mut running_delete = false;
    // The last release kept something and a retry was allowed: retiring
    // now would strand it.
    let mut holding = false;
    let mut closed = false;
    let mut run = Run {
        steps: Vec::new(),
        executed: 0,
        replied: 0,
        exited: false,
    };

    while run.steps.len() < MAX_STEPS {
        let input = match effects.pop_front() {
            Some(Effect::Execute) => {
                run.executed += 1;
                Input::Ran {
                    deleted: running_delete,
                }
            }
            Some(Effect::Reply) => {
                run.replied += 1;
                continue;
            }
            Some(Effect::ReleaseIdle { attempt }) => {
                assert_eq!(attempt, state.attempts);
                let outcome = releases.next().unwrap();
                holding = !outcome.holds_nothing();
                Input::Released(outcome)
            }
            Some(Effect::AskRetryPolicy) => {
                holding = world.retries;
                Input::RetryPolicy {
                    retries: world.retries,
                }
            }
            Some(Effect::TryRetire) => {
                // The map lock: a command sent first keeps the worker.
                let queued = arrivals.front().is_some_and(|&(at, _)| at <= now);
                Input::Retired { removed: !queued }
            }
            Some(Effect::Exit) => {
                assert!(
                    !holding || state.deleted || closed,
                    "retired while holding the session"
                );
                assert_eq!(run.executed, run.replied, "a caller never heard back");
                run.exited = true;
                return run;
            }
            None => {
                let deadline = state.next_deadline().expect("waiting without a deadline");
                match arrivals.front().copied() {
                    Some((arrival, deletes)) if arrival <= deadline => {
                        arrivals.pop_front();
                        now = now.max(arrival);
                        running_delete = deletes;
                        holding = true;
                        Input::Command
                    }
                    None if world.closes => {
                        closed = true;
                        Input::ChannelClosed
                    }
                    _ => {
                        now = deadline;
                        Input::Tick
                    }
                }
            }
        };
        let before = state;
        let (next, emitted) =
            transition(&state, &input, &context(now)).expect("the shell answered what was asked");
        next.invariants().unwrap();
        if let Some(new) = next.next_deadline()
            && next.attempts > before.attempts
        {
            assert!(
                [1, 2, 4, 16]
                    .iter()
                    .any(|factor| new - now == TIMEOUT * *factor),
                "waits are 1, 2, 4 or 16 timeouts"
            );
        }
        run.steps.push((input, emitted.clone()));
        state = next;
        effects.extend(emitted);
    }
    // A session that never releases keeps its worker for good: that is what
    // the retry flag asks for.
    assert!(holding && world.retries, "the simulation did not settle");
    run
}

proptest! {
    #[test]
    fn the_worker_never_strands_a_session_or_a_caller(world in any_world()) {
        let run = simulate(&world);
        prop_assert!(run.exited || world.retries);
    }

    #[test]
    fn the_same_world_gives_the_same_run(world in any_world()) {
        prop_assert_eq!(simulate(&world), simulate(&world));
    }
}
