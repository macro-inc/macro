//! A session command worker's lifecycle as a pure machine: when it runs a
//! command, when it tries to release its idle session, how long it waits
//! between tries, and when it may exit.
//!
//! [`transition`] does no I/O, reads no clock and awaits nothing: the time
//! arrives in [`Context`], and every answer from the world (a command, the
//! release, the retry flag, the map lock) arrives as an [`Input`]. The shell,
//! `queue.rs`'s `run_session_worker`, carries out each [`Effect`] in order
//! and feeds back what it found. Tests drive the machine directly
//! (`worker/test.rs`), with no tokio and no waiting.

use std::time::{Duration, Instant};

use super::idle::IdleRelease;

#[cfg(test)]
mod test;

/// Where the worker is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(super) enum Phase {
    /// Waiting for a command until `deadline`, then trying a release.
    Idle {
        /// When the idle session is tried for release.
        deadline: Instant,
    },
    /// Running a command.
    Running,
    /// Releasing the idle session's local state.
    Releasing,
    /// Asking whether a release that kept the session is tried again.
    AskingRetry {
        /// What the release came to.
        outcome: IdleRelease,
    },
    /// Removing the worker's own map entry.
    Retiring {
        /// A finished delete's caller has not heard back yet.
        reply: bool,
    },
    /// The worker returned.
    Exited,
}

/// Everything the machine knows about one worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct WorkerState {
    /// Where the worker is.
    pub(super) phase: Phase,
    /// Releases tried since the session's last command that left something
    /// held here.
    pub(super) attempts: u32,
    /// Of those, the ones that replayed the log or failed: what the wait
    /// before the next try grows with.
    pub(super) backoffs: u32,
    /// The worker ran its session's delete: it takes no more commands.
    pub(super) deleted: bool,
}

/// Facts the shell gathers before each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Context {
    /// The current time.
    pub(super) now: Instant,
    /// How long a worker waits for a command before trying a release.
    pub(super) idle_timeout: Duration,
}

/// What the shell reports: an arrival, or the answer to an [`Effect`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(super) enum Input {
    /// A command came off the channel.
    Command,
    /// The idle deadline passed.
    Tick,
    /// Every sender is gone: the map no longer holds this channel, and
    /// whoever removed it owns what the session holds.
    ChannelClosed,
    /// [`Effect::Execute`] ran the command; `deleted` when it was the
    /// session's delete and it succeeded.
    Ran {
        /// The session is deleted.
        deleted: bool,
    },
    /// [`Effect::Execute`] failed before running the command; its caller
    /// still has to hear back.
    NotRun,
    /// [`Effect::ReleaseIdle`] came to this.
    Released(IdleRelease),
    /// [`Effect::AskRetryPolicy`] answered.
    RetryPolicy {
        /// A release that kept the session is tried again.
        retries: bool,
    },
    /// [`Effect::TryRetire`] answered.
    Retired {
        /// The worker's entry was removed: it exits.
        removed: bool,
    },
}

/// Work for the shell, carried out in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub(super) enum Effect {
    /// Run the command just received and answer [`Input::Ran`] or
    /// [`Input::NotRun`].
    Execute,
    /// Send the finished command's result to its caller.
    Reply,
    /// Try to release the idle session; `attempt` counts the earlier tries
    /// since its last command.
    ReleaseIdle {
        /// Earlier tries since the session's last command.
        attempt: u32,
    },
    /// Ask whether a release that kept the session is tried again.
    AskRetryPolicy,
    /// Remove the worker's own entry if its channel is still the session's
    /// and empty.
    TryRetire,
    /// Return from the worker.
    Exit,
}

/// An input the current phase never asks for: a bug in the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("session worker got {input:?} while {phase:?}")]
pub(super) struct Unexpected {
    /// The phase it arrived in.
    pub(super) phase: Phase,
    /// The input.
    pub(super) input: Input,
}

/// How long a worker waits for a command before it tries to release its
/// session, after `backoffs` tries that replayed the log and kept the session,
/// or failed ([`IdleRelease::backs_off`]). A session that stays unreleasable
/// (its log rebuilds differently) is checked again at `timeout`, twice it,
/// four times it, then every sixteen times it: each check reads and replays
/// the session's whole log.
pub(super) fn idle_wait(timeout: Duration, backoffs: u32) -> Duration {
    let factor = match backoffs {
        0 => 1,
        1 => 2,
        2 => 4,
        _ => 16,
    };
    timeout.saturating_mul(factor)
}

impl WorkerState {
    /// A new worker, waiting for its first command.
    pub(super) fn start(context: &Context) -> Self {
        Self {
            phase: Phase::Idle {
                deadline: context.now + context.idle_timeout,
            },
            attempts: 0,
            backoffs: 0,
            deleted: false,
        }
    }

    /// When the shell should report [`Input::Tick`], while the worker waits
    /// for a command. `None` when it isn't waiting: the shell reads the
    /// channel only then.
    pub(super) fn next_deadline(&self) -> Option<Instant> {
        match self.phase {
            Phase::Idle { deadline } => Some(deadline),
            Phase::Running
            | Phase::Releasing
            | Phase::AskingRetry { .. }
            | Phase::Retiring { .. }
            | Phase::Exited => None,
        }
    }

    /// What holds after every step.
    pub(super) fn invariants(&self) -> Result<(), &'static str> {
        if self.backoffs > self.attempts {
            return Err("more backoffs than release attempts");
        }
        if matches!(self.phase, Phase::Retiring { reply: true }) && !self.deleted {
            return Err("a reply held for retiring without a delete");
        }
        Ok(())
    }

    fn idle(self, context: &Context) -> Self {
        Self {
            phase: Phase::Idle {
                deadline: context.now + idle_wait(context.idle_timeout, self.backoffs),
            },
            ..self
        }
    }
}

/// Apply one input.
pub(super) fn transition(
    state: &WorkerState,
    input: &Input,
    context: &Context,
) -> Result<(WorkerState, Vec<Effect>), Unexpected> {
    let state = *state;
    let unexpected = Err(Unexpected {
        phase: state.phase,
        input: *input,
    });
    let next = match (state.phase, *input) {
        (Phase::Idle { .. }, Input::Command) => (
            WorkerState {
                phase: Phase::Running,
                attempts: 0,
                backoffs: 0,
                ..state
            },
            vec![Effect::Execute],
        ),
        (Phase::Idle { deadline }, Input::Tick) if context.now < deadline => (state, vec![]),
        (Phase::Idle { .. }, Input::Tick) => (
            WorkerState {
                phase: Phase::Releasing,
                ..state
            },
            vec![Effect::ReleaseIdle {
                attempt: state.attempts,
            }],
        ),
        (Phase::Idle { .. }, Input::ChannelClosed) => (
            WorkerState {
                phase: Phase::Exited,
                ..state
            },
            vec![Effect::Exit],
        ),

        // A deleted session takes no more commands, so its worker goes with
        // it, before the caller hears the delete finished. Anything already
        // queued behind the delete keeps it running until that is answered,
        // and it retires right after.
        (Phase::Running, Input::Ran { deleted }) if state.deleted || deleted => (
            WorkerState {
                phase: Phase::Retiring { reply: true },
                deleted: true,
                ..state
            },
            vec![Effect::TryRetire],
        ),
        (Phase::Running, Input::Ran { .. } | Input::NotRun) => {
            (state.idle(context), vec![Effect::Reply])
        }

        // A session still held stays with its worker, or nothing would ever
        // try again before its next command, unless the kill switch turns
        // retries off.
        (Phase::Releasing, Input::Released(outcome)) if outcome.holds_nothing() => (
            WorkerState {
                phase: Phase::Retiring { reply: false },
                ..state
            },
            vec![Effect::TryRetire],
        ),
        (Phase::Releasing, Input::Released(outcome)) => (
            WorkerState {
                phase: Phase::AskingRetry { outcome },
                ..state
            },
            vec![Effect::AskRetryPolicy],
        ),
        (Phase::AskingRetry { .. }, Input::RetryPolicy { retries: false }) => (
            WorkerState {
                phase: Phase::Retiring { reply: false },
                ..state
            },
            vec![Effect::TryRetire],
        ),
        (Phase::AskingRetry { outcome }, Input::RetryPolicy { retries: true }) => {
            let next = WorkerState {
                attempts: state.attempts.saturating_add(1),
                backoffs: if outcome.backs_off() {
                    state.backoffs.saturating_add(1)
                } else {
                    state.backoffs
                },
                ..state
            };
            (next.idle(context), vec![])
        }

        (Phase::Retiring { reply }, Input::Retired { removed: true }) => (
            WorkerState {
                phase: Phase::Exited,
                ..state
            },
            if reply {
                vec![Effect::Reply, Effect::Exit]
            } else {
                vec![Effect::Exit]
            },
        ),
        // A command was sent under the map lock first: stay to run it.
        (Phase::Retiring { reply }, Input::Retired { removed: false }) => (
            state.idle(context),
            if reply { vec![Effect::Reply] } else { vec![] },
        ),

        (
            Phase::Idle { .. },
            Input::Ran { .. }
            | Input::NotRun
            | Input::Released(_)
            | Input::RetryPolicy { .. }
            | Input::Retired { .. },
        )
        | (
            Phase::Running,
            Input::Command
            | Input::Tick
            | Input::ChannelClosed
            | Input::Released(_)
            | Input::RetryPolicy { .. }
            | Input::Retired { .. },
        )
        | (
            Phase::Releasing,
            Input::Command
            | Input::Tick
            | Input::ChannelClosed
            | Input::Ran { .. }
            | Input::NotRun
            | Input::RetryPolicy { .. }
            | Input::Retired { .. },
        )
        | (
            Phase::AskingRetry { .. },
            Input::Command
            | Input::Tick
            | Input::ChannelClosed
            | Input::Ran { .. }
            | Input::NotRun
            | Input::Released(_)
            | Input::Retired { .. },
        )
        | (
            Phase::Retiring { .. },
            Input::Command
            | Input::Tick
            | Input::ChannelClosed
            | Input::Ran { .. }
            | Input::NotRun
            | Input::Released(_)
            | Input::RetryPolicy { .. },
        )
        | (Phase::Exited, _) => return unexpected,
    };
    Ok(next)
}
