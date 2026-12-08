use ai_billing_core::{AiAdmissionError, DenyReason};
use ai_usage_core::UsageAmount;
use chrono::TimeZone;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use proptest::prelude::*;

use super::*;
use crate::admission::{AuthFailure, Placement};
use crate::meter::UnmeteredReason;

const PAYER: &str = "macro|payer@example.com";

fn at(seconds: i64) -> Context {
    Context {
        now: Utc.timestamp_opt(1_765_000_000 + seconds, 0).unwrap(),
    }
}

fn subject() -> Subject {
    Subject {
        payer: MacroUserIdStr::parse_from_str(PAYER).unwrap().into_owned(),
        agent: None,
        entity: None,
    }
}

/// The OpenAI and Gemini gateway's order and rule.
fn brain_profile() -> CallProfile {
    CallProfile {
        order: CheckOrder::new(vec![
            Check::Authenticated,
            Check::RolloutEnabled,
            Check::Allowance,
            Check::ModelAllowed,
        ])
        .unwrap(),
        rule: MeterRule::TerminalOnly,
        drain: TimeDelta::minutes(10),
        shutdown_grace: TimeDelta::seconds(30),
    }
}

fn tokens(output: u64) -> UsageAmount {
    UsageAmount::Tokens {
        input: 10,
        output,
        cache_read: 0,
        cache_write: 0,
    }
}

fn report(output: u64, terminal: bool) -> Input {
    Input::Observed(UsageObservation {
        amount: tokens(output),
        terminal,
    })
}

/// Feed `inputs` at `context`, returning the state and every effect.
fn run(state: State, inputs: &[(Input, Context)]) -> (State, Vec<Effect>) {
    inputs.iter().fold(
        (state, Vec::new()),
        |(state, mut effects), (input, context)| {
            let (next, more) = transition(&state, input, context).unwrap();
            effects.extend(more);
            (next, effects)
        },
    )
}

fn passing() -> Vec<(Input, Context)> {
    vec![
        (Input::Arrived, at(0)),
        (
            Input::Answered(CheckAnswer::Authenticated(Ok(subject()))),
            at(0),
        ),
        (Input::Answered(CheckAnswer::RolloutEnabled(true)), at(0)),
        (Input::Answered(CheckAnswer::Allowance(Ok(()))), at(0)),
        (Input::Answered(CheckAnswer::ModelAllowed(Ok(()))), at(0)),
    ]
}

#[test]
fn an_admitted_call_asks_in_order_forwards_and_settles_once() {
    let mut inputs = passing();
    inputs.extend([
        (Input::Head { status: 200 }, at(1)),
        (report(3, false), at(1)),
        (report(9, true), at(2)),
        (Input::UpstreamEnded, at(2)),
    ]);
    let (state, effects) = run(State::new(brain_profile()), &inputs);

    assert_eq!(
        effects,
        vec![
            Effect::Ask(Check::Authenticated),
            Effect::Ask(Check::RolloutEnabled),
            Effect::Ask(Check::Allowance),
            Effect::Ask(Check::ModelAllowed),
            Effect::Forward,
            Effect::Settle(Metered::Usage(tokens(9))),
        ]
    );
    assert_eq!(state.subject, Some(subject()));
    assert_eq!(state.head, Some(200));
    assert_eq!(
        state.phase,
        Phase::Done(Terminal::Settled(Metered::Usage(tokens(9))))
    );
}

/// The first refusal stops the chain: no later check, above all no billing
/// read, is asked.
#[test]
fn a_refusal_stops_the_checks_and_never_forwards() {
    let (state, effects) = run(
        State::new(brain_profile()),
        &[
            (Input::Arrived, at(0)),
            (
                Input::Answered(CheckAnswer::Authenticated(Ok(subject()))),
                at(0),
            ),
            (Input::Answered(CheckAnswer::RolloutEnabled(false)), at(0)),
        ],
    );

    assert_eq!(
        effects,
        vec![
            Effect::Ask(Check::Authenticated),
            Effect::Ask(Check::RolloutEnabled),
            Effect::Refuse(Refusal::AgentTeammatesOff),
        ]
    );
    assert_eq!(
        state.phase,
        Phase::Done(Terminal::Refused(Refusal::AgentTeammatesOff))
    );
}

#[test]
fn a_billing_denial_refuses_with_billings_reason() {
    let denied = AiAdmissionError::Denied(DenyReason::AllowanceExhausted);
    let mut inputs = passing();
    inputs.truncate(3);
    inputs.push((Input::Answered(CheckAnswer::Allowance(Err(denied))), at(0)));
    let (_, effects) = run(State::new(brain_profile()), &inputs);

    assert_eq!(
        effects.last(),
        Some(&Effect::Refuse(Refusal::Billing(denied)))
    );
}

#[test]
fn an_answer_to_another_check_is_a_shell_bug() {
    let (state, _) = run(State::new(brain_profile()), &[(Input::Arrived, at(0))]);

    assert_eq!(
        transition(
            &state,
            &Input::Answered(CheckAnswer::Allowance(Ok(()))),
            &at(0)
        ),
        Err(Rejected::WrongAnswer {
            asked: Check::Authenticated,
            answered: Check::Allowance,
        })
    );
    assert_eq!(
        transition(&state, &Input::UpstreamEnded, &at(0)),
        Err(Rejected::Unexpected {
            phase: "awaiting",
            input: "upstream_ended",
        })
    );
}

/// A caller that hangs up mid-answer still pays for it: the answer is read
/// until the provider ends it.
#[test]
fn a_caller_that_hangs_up_is_billed_when_the_answer_ends() {
    let mut inputs = passing();
    inputs.extend([
        (Input::Head { status: 200 }, at(1)),
        (Input::CallerGone, at(5)),
        (Input::Tick, at(60)),
        (report(40, true), at(90)),
        (Input::UpstreamEnded, at(90)),
    ]);
    let (_, effects) = run(State::new(brain_profile()), &inputs);

    assert_eq!(
        effects[5..],
        [
            Effect::WakeAt(at(5).now + TimeDelta::minutes(10)),
            Effect::Settle(Metered::Usage(tokens(40))),
        ]
    );
}

/// The drain ends at its deadline: reading stops and the call settles on
/// what it saw.
#[test]
fn a_drain_that_runs_out_cancels_and_settles() {
    let mut inputs = passing();
    inputs.extend([
        (report(3, false), at(1)),
        (Input::CallerGone, at(5)),
        (Input::Tick, at(5 + 600)),
    ]);
    let (state, effects) = run(State::new(brain_profile()), &inputs);

    assert_eq!(
        effects[5..],
        [
            Effect::WakeAt(at(605).now),
            Effect::CancelUpstream,
            Effect::Settle(Metered::Unmetered(UnmeteredReason::Interrupted)),
        ]
    );
    assert!(matches!(state.phase, Phase::Done(_)));
}

/// Stopping the service shortens a drain to the shutdown grace, never
/// lengthens it.
#[test]
fn shutting_down_shortens_a_drain() {
    let mut inputs = passing();
    inputs.extend([(Input::CallerGone, at(5)), (Input::ShuttingDown, at(10))]);
    let (state, effects) = run(State::new(brain_profile()), &inputs);

    assert_eq!(effects.last(), Some(&Effect::WakeAt(at(40).now)));
    let (_, none) = transition(&state, &Input::ShuttingDown, &at(20)).unwrap();
    assert_eq!(none, Vec::new());
}

#[test]
fn an_unreachable_provider_is_refused_and_bills_nothing() {
    let mut inputs = passing();
    inputs.push((Input::Unreachable, at(1)));
    let (state, effects) = run(State::new(brain_profile()), &inputs);

    assert_eq!(
        effects.last(),
        Some(&Effect::Refuse(Refusal::UpstreamUnreachable))
    );
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Settle(_)))
    );
    assert_eq!(
        state.phase,
        Phase::Done(Terminal::Refused(Refusal::UpstreamUnreachable))
    );
}

#[test]
fn a_caller_gone_during_the_checks_abandons_the_call() {
    let (state, effects) = run(
        State::new(brain_profile()),
        &[(Input::Arrived, at(0)), (Input::CallerGone, at(0))],
    );

    assert_eq!(effects, vec![Effect::Ask(Check::Authenticated)]);
    assert_eq!(state.phase, Phase::Done(Terminal::Abandoned));
}

/// A step of a random call: an input, or an answer to whatever check is open.
#[derive(Debug, Clone)]
enum Step {
    Answer { pass: bool },
    Input(Input),
    Later { seconds: i64 },
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => any::<bool>().prop_map(|pass| Step::Answer { pass }),
        1 => Just(Step::Input(Input::Arrived)),
        1 => Just(Step::Input(Input::Unreachable)),
        1 => (100u16..600).prop_map(|status| Step::Input(Input::Head { status })),
        2 => (0u64..100, any::<bool>()).prop_map(|(output, terminal)| Step::Input(report(output, terminal))),
        1 => Just(Step::Input(Input::CallerGone)),
        1 => Just(Step::Input(Input::UpstreamBroke)),
        1 => Just(Step::Input(Input::UpstreamEnded)),
        1 => Just(Step::Input(Input::Tick)),
        1 => Just(Step::Input(Input::ShuttingDown)),
        1 => (0i64..900).prop_map(|seconds| Step::Later { seconds }),
    ]
}

fn answer(check: Check, pass: bool) -> CheckAnswer {
    match check {
        Check::Authenticated => CheckAnswer::Authenticated(if pass {
            Ok(subject())
        } else {
            Err(AuthFailure::Missing)
        }),
        Check::NotHeld => CheckAnswer::NotHeld((!pass).then_some(10)),
        Check::RolloutEnabled => CheckAnswer::RolloutEnabled(pass),
        Check::OwnerIsUser => CheckAnswer::OwnerIsUser(pass),
        Check::OnComputer => CheckAnswer::OnComputer(if pass {
            Placement::Macro
        } else {
            Placement::Elsewhere
        }),
        Check::WakeHeader => CheckAnswer::WakeHeader(pass),
        Check::ModelAllowed => CheckAnswer::ModelAllowed(if pass {
            Ok(())
        } else {
            Err(crate::admission::RequestedModel::new("unlisted").unwrap())
        }),
        Check::RequestPolicy => {
            CheckAnswer::RequestPolicy(if pass { Ok(()) } else { Err("refused") })
        }
        Check::UpstreamConfigured => CheckAnswer::UpstreamConfigured(pass),
        Check::Allowance => CheckAnswer::Allowance(if pass {
            Ok(())
        } else {
            Err(AiAdmissionError::Unavailable)
        }),
        Check::RunSlot => CheckAnswer::RunSlot(pass),
    }
}

/// Drive a call through `steps`, skipping inputs its phase rejects, then
/// let the provider end it. Returns every effect.
fn drive(steps: &[Step]) -> (State, Vec<Effect>) {
    let mut state = State::new(brain_profile());
    let mut effects = Vec::new();
    let mut now = 0;
    for step in steps {
        let input = match step {
            Step::Later { seconds } => {
                now += seconds;
                continue;
            }
            Step::Answer { pass } => match &state.phase {
                Phase::Awaiting(check) => Input::Answered(answer(*check, *pass)),
                _ => continue,
            },
            Step::Input(input) => input.clone(),
        };
        if let Ok((next, more)) = transition(&state, &input, &at(now)) {
            state = next;
            effects.extend(more);
        }
    }
    if let Ok((next, more)) = transition(&state, &Input::UpstreamEnded, &at(now)) {
        state = next;
        effects.extend(more);
    }
    (state, effects)
}

fn count(effects: &[Effect], wanted: fn(&Effect) -> bool) -> usize {
    effects.iter().filter(|effect| wanted(effect)).count()
}

proptest! {
    #[test]
    fn every_call_keeps_the_invariants(steps in proptest::collection::vec(step(), 0..40)) {
        let (state, effects) = drive(&steps);
        let forwards = count(&effects, |effect| matches!(effect, Effect::Forward));
        let refusals = count(&effects, |effect| matches!(effect, Effect::Refuse(_)));
        let settles = count(&effects, |effect| matches!(effect, Effect::Settle(_)));

        // Forwarded at most once, refused at most once, and a refused call
        // is never forwarded unless the provider itself was unreachable.
        prop_assert!(forwards <= 1);
        prop_assert!(refusals <= 1);
        let unreachable = effects.contains(&Effect::Refuse(Refusal::UpstreamUnreachable));
        prop_assert!(!(forwards == 1 && refusals == 1) || unreachable);

        // Every forwarded call settles exactly once, unless it never reached
        // the provider; nothing else ever settles.
        prop_assert_eq!(settles, usize::from(forwards == 1 && !unreachable));

        // Checks are asked in the gateway's order, each at most once, and
        // none after a refusal.
        let asked: Vec<Check> = effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Ask(check) => Some(*check),
                _ => None,
            })
            .collect();
        prop_assert_eq!(&asked[..], &state.profile.order.checks()[..asked.len()]);
        if let Some(refused) = effects.iter().position(|effect| matches!(effect, Effect::Refuse(_))) {
            prop_assert!(!effects[refused..].iter().any(|effect| matches!(effect, Effect::Ask(_) | Effect::Forward)));
        }

        // The same call twice gives the same result.
        prop_assert_eq!(drive(&steps), (state, effects));
    }
}
