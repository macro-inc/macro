//! One metered call, as a pure state machine: admitted check by check,
//! forwarded, metered while its answer streams (and drains after the caller
//! hangs up), and settled exactly once.
//!
//! The shell owns the call's task, feeds it [`Input`]s one at a time with the
//! time in [`Context`], and carries out the [`Effect`]s in order
//! (sync-cores §3, flavour B).

use chrono::{DateTime, TimeDelta, Utc};

use crate::admission::{Admission, Check, CheckAnswer, CheckOrder, Refusal, Subject, admit};
use crate::meter::{CallEnd, MeterRule, Metered, UsageObservation, UsageSoFar, meter};

#[cfg(test)]
mod test;

/// What a gateway declares about its calls, unchanged for its life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallProfile {
    /// The checks asked before forwarding, in order.
    pub order: CheckOrder,
    /// How reported usage becomes the bill.
    pub rule: MeterRule,
    /// How long an answer is still read for its usage after the caller hangs
    /// up.
    pub drain: TimeDelta,
    /// How long a draining answer is still read once the service is stopping.
    pub shutdown_grace: TimeDelta,
}

/// Where a call is.
#[derive(Debug, Clone, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Phase {
    /// Not started.
    Arriving,
    /// Waiting for the shell's answer to this check.
    Awaiting(Check),
    /// Sent upstream; no answer yet.
    Forwarding,
    /// The provider answered; its body is being passed on.
    Answering,
    /// The caller is gone; the answer is read for its usage until `until`.
    Draining {
        /// When reading stops.
        until: DateTime<Utc>,
    },
    /// Over.
    Done(Terminal),
}

/// How a call ended.
#[derive(Debug, Clone, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Terminal {
    /// The gateway answered it without the provider.
    Refused(Refusal),
    /// The caller hung up before it was forwarded.
    Abandoned,
    /// It was forwarded and settled.
    Settled(Metered),
}

/// Everything the machine knows of one call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    /// The gateway's declarations.
    pub profile: CallProfile,
    /// Where the call is.
    pub phase: Phase,
    /// Who pays, once authenticated.
    pub subject: Option<Subject>,
    /// The usage reported so far.
    pub usage: UsageSoFar,
    /// The provider's status, once it answered.
    pub head: Option<u16>,
}

impl State {
    /// A call about to arrive at a gateway with `profile`.
    pub fn new(profile: CallProfile) -> Self {
        Self {
            profile,
            phase: Phase::Arriving,
            subject: None,
            usage: UsageSoFar::default(),
            head: None,
        }
    }
}

/// Something that happened to the call.
#[derive(Debug, Clone, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Input {
    /// The request arrived.
    Arrived,
    /// The shell's answer to the open check.
    Answered(CheckAnswer),
    /// The request could not be sent upstream.
    Unreachable,
    /// The provider answered with this status.
    Head {
        /// The HTTP status.
        status: u16,
    },
    /// The adapter's parser read a usage report from the answer.
    Observed(UsageObservation),
    /// The caller hung up or stopped reading.
    CallerGone,
    /// The answer broke, or the provider went quiet too long.
    UpstreamBroke,
    /// The provider ended its answer.
    UpstreamEnded,
    /// A wake-up the machine asked for came due.
    Tick,
    /// The service is stopping.
    ShuttingDown,
}

/// Work for the shell, carried out in order.
#[derive(Debug, Clone, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Effect {
    /// Gather this fact and answer it.
    Ask(Check),
    /// Answer the caller with this refusal, in the adapter's dialect.
    Refuse(Refusal),
    /// Send the request upstream with Macro's key, on a tracked task.
    Forward,
    /// Stop reading the provider's answer.
    CancelUpstream,
    /// Send [`Input::Tick`] at this time.
    WakeAt(DateTime<Utc>),
    /// Record the call's bill against its subject, or count why there is
    /// none.
    Settle(Metered),
}

/// Facts the shell gathers before each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context {
    /// The time now.
    pub now: DateTime<Utc>,
}

/// An input that cannot happen in the call's phase: a shell bug, never a
/// caller's refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejected {
    /// `input` arrived in `phase`.
    Unexpected {
        /// The phase's tag.
        phase: &'static str,
        /// The input's tag.
        input: &'static str,
    },
    /// The answer is to `answered`, but `asked` is open.
    WrongAnswer {
        /// The open check.
        asked: Check,
        /// The check the answer is to.
        answered: Check,
    },
}

/// The call after `input`, and what the shell does about it.
pub fn transition(
    state: &State,
    input: &Input,
    context: &Context,
) -> Result<(State, Vec<Effect>), Rejected> {
    let unexpected = || Rejected::Unexpected {
        phase: (&state.phase).into(),
        input: input.into(),
    };
    let unchanged = || Ok((state.clone(), Vec::new()));
    match (&state.phase, input) {
        (Phase::Arriving, Input::Arrived) => Ok(match state.profile.order.after(None) {
            Some(first) => (
                state.with_phase(Phase::Awaiting(first)),
                vec![Effect::Ask(first)],
            ),
            None => (state.with_phase(Phase::Forwarding), vec![Effect::Forward]),
        }),
        (Phase::Awaiting(asked), Input::Answered(answer)) => {
            if answer.check() != *asked {
                return Err(Rejected::WrongAnswer {
                    asked: *asked,
                    answered: answer.check(),
                });
            }
            let mut next = state.clone();
            if let CheckAnswer::Authenticated(Ok(subject)) = answer {
                next.subject = Some(subject.clone());
            }
            Ok(match admit(&state.profile.order, answer) {
                Admission::Next(check) => {
                    next.phase = Phase::Awaiting(check);
                    (next, vec![Effect::Ask(check)])
                }
                Admission::Admitted => {
                    next.phase = Phase::Forwarding;
                    (next, vec![Effect::Forward])
                }
                Admission::Refused(refusal) => {
                    next.phase = Phase::Done(Terminal::Refused(refusal.clone()));
                    (next, vec![Effect::Refuse(refusal)])
                }
            })
        }
        (Phase::Awaiting(_), Input::CallerGone) => Ok((
            state.with_phase(Phase::Done(Terminal::Abandoned)),
            Vec::new(),
        )),
        (Phase::Forwarding, Input::Unreachable) => {
            let refusal = Refusal::UpstreamUnreachable;
            Ok((
                state.with_phase(Phase::Done(Terminal::Refused(refusal.clone()))),
                vec![Effect::Refuse(refusal)],
            ))
        }
        (Phase::Forwarding, Input::Head { status }) => {
            let mut next = state.with_phase(Phase::Answering);
            next.head = Some(*status);
            Ok((next, Vec::new()))
        }
        (
            Phase::Forwarding | Phase::Answering | Phase::Draining { .. },
            Input::Observed(report),
        ) => {
            let mut next = state.clone();
            next.usage = state.usage.observe(state.profile.rule, report);
            Ok((next, Vec::new()))
        }
        (Phase::Forwarding | Phase::Answering | Phase::Draining { .. }, Input::UpstreamEnded) => {
            Ok(state.settle(CallEnd::Finished, Vec::new()))
        }
        (Phase::Forwarding | Phase::Answering | Phase::Draining { .. }, Input::UpstreamBroke) => {
            Ok(state.settle(CallEnd::Broke, Vec::new()))
        }
        (Phase::Forwarding | Phase::Answering, Input::CallerGone) => {
            Ok(state.drain_until(context.now + state.profile.drain))
        }
        (Phase::Forwarding | Phase::Answering, Input::ShuttingDown) => {
            Ok(state.drain_until(context.now + state.profile.shutdown_grace))
        }
        (Phase::Draining { until }, Input::ShuttingDown) => {
            let sooner = context.now + state.profile.shutdown_grace;
            if sooner < *until {
                Ok(state.drain_until(sooner))
            } else {
                unchanged()
            }
        }
        (Phase::Draining { until }, Input::Tick) => {
            if context.now >= *until {
                Ok(state.settle(CallEnd::CutOff, vec![Effect::CancelUpstream]))
            } else {
                unchanged()
            }
        }
        (Phase::Draining { .. }, Input::Head { status }) => {
            let mut next = state.clone();
            next.head = Some(*status);
            Ok((next, Vec::new()))
        }
        // Stale: a timer, hang-up or stop that no longer changes anything.
        (
            Phase::Arriving | Phase::Awaiting(_) | Phase::Forwarding | Phase::Answering,
            Input::Tick,
        )
        | (Phase::Arriving | Phase::Awaiting(_), Input::ShuttingDown)
        | (Phase::Draining { .. }, Input::CallerGone)
        | (Phase::Done(_), _) => unchanged(),
        (Phase::Arriving, Input::CallerGone) => Ok((
            state.with_phase(Phase::Done(Terminal::Abandoned)),
            Vec::new(),
        )),
        (
            Phase::Arriving,
            Input::Answered(_)
            | Input::Unreachable
            | Input::Head { .. }
            | Input::Observed(_)
            | Input::UpstreamBroke
            | Input::UpstreamEnded,
        )
        | (
            Phase::Awaiting(_),
            Input::Arrived
            | Input::Unreachable
            | Input::Head { .. }
            | Input::Observed(_)
            | Input::UpstreamBroke
            | Input::UpstreamEnded,
        )
        | (
            Phase::Forwarding | Phase::Answering | Phase::Draining { .. },
            Input::Arrived | Input::Answered(_),
        )
        | (Phase::Answering | Phase::Draining { .. }, Input::Unreachable)
        | (Phase::Answering, Input::Head { .. }) => Err(unexpected()),
    }
}

impl State {
    fn with_phase(&self, phase: Phase) -> Self {
        Self {
            phase,
            ..self.clone()
        }
    }

    fn drain_until(&self, until: DateTime<Utc>) -> (Self, Vec<Effect>) {
        (
            self.with_phase(Phase::Draining { until }),
            vec![Effect::WakeAt(until)],
        )
    }

    fn settle(&self, end: CallEnd, mut effects: Vec<Effect>) -> (Self, Vec<Effect>) {
        let metered = meter(self.profile.rule, &self.usage, end);
        effects.push(Effect::Settle(metered));
        (
            self.with_phase(Phase::Done(Terminal::Settled(metered))),
            effects,
        )
    }
}
