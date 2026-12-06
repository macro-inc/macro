use std::time::Duration;

use super::*;

fn tokens(input: u64, output: u64) -> UsageAmount {
    UsageAmount::Tokens {
        input,
        output,
        cache_read: 0,
        cache_write: 0,
    }
}

fn seen(rule: MeterRule, reports: &[(UsageAmount, bool)]) -> UsageSoFar {
    reports
        .iter()
        .fold(UsageSoFar::default(), |seen, (amount, terminal)| {
            seen.observe(
                rule,
                &UsageObservation {
                    amount: *amount,
                    terminal: *terminal,
                },
            )
        })
}

/// The Anthropic gateway's rule: the latest report bills, finished or not.
#[test]
fn last_write_wins_bills_the_latest_report_even_when_interrupted() {
    let rule = MeterRule::LastWriteWins;
    let seen = seen(rule, &[(tokens(25, 1), false), (tokens(25, 15), false)]);
    assert_eq!(
        meter(rule, &seen, CallEnd::Finished),
        Metered::Usage(tokens(25, 15))
    );
    assert_eq!(
        meter(rule, &seen, CallEnd::Broke),
        Metered::Usage(tokens(25, 15))
    );
    assert_eq!(
        meter(
            rule,
            &self::seen(rule, &[(tokens(0, 0), true)]),
            CallEnd::Finished
        ),
        Metered::Unmetered(UnmeteredReason::ZeroUsage)
    );
    assert_eq!(
        meter(rule, &UsageSoFar::default(), CallEnd::Finished),
        Metered::Unmetered(UnmeteredReason::NotReported)
    );
}

/// The OpenAI, Gemini and Fireworks gateways' rule: only a terminal report
/// bills, so a broken answer bills nothing.
#[test]
fn terminal_only_bills_only_a_finished_answer() {
    let rule = MeterRule::TerminalOnly;
    let partial = seen(rule, &[(tokens(10, 3), false)]);
    assert_eq!(
        meter(rule, &partial, CallEnd::Broke),
        Metered::Unmetered(UnmeteredReason::Interrupted)
    );
    assert_eq!(
        meter(rule, &partial, CallEnd::Finished),
        Metered::Unmetered(UnmeteredReason::NotReported)
    );
    let finished = seen(rule, &[(tokens(10, 3), false), (tokens(10, 9), true)]);
    assert_eq!(
        meter(rule, &finished, CallEnd::CutOff),
        Metered::Usage(tokens(10, 9))
    );
    assert_eq!(
        meter(
            rule,
            &seen(rule, &[(tokens(0, 0), true)]),
            CallEnd::Finished
        ),
        Metered::Usage(tokens(0, 0))
    );
}

/// Speech: reports add up, kind by kind.
#[test]
fn accumulate_sums_reports() {
    let rule = MeterRule::Accumulate;
    let audio = |seconds| UsageAmount::Audio {
        duration: Duration::from_secs(seconds),
    };
    let seen = seen(rule, &[(audio(2), false), (audio(3), false)]);
    assert_eq!(meter(rule, &seen, CallEnd::Broke), Metered::Usage(audio(5)));
    assert_eq!(
        meter(rule, &UsageSoFar::default(), CallEnd::CutOff),
        Metered::Unmetered(UnmeteredReason::Interrupted)
    );
}

/// Web search: a call that reported nothing bills the floor.
#[test]
fn floor_bills_the_floor_when_nothing_was_reported() {
    let rule = MeterRule::Floor { credits: 1 };
    assert_eq!(
        meter(rule, &UsageSoFar::default(), CallEnd::Finished),
        Metered::Usage(UsageAmount::ProviderCredits { credits: 1 })
    );
    let reported = seen(rule, &[(UsageAmount::ProviderCredits { credits: 2 }, true)]);
    assert_eq!(
        meter(rule, &reported, CallEnd::Finished),
        Metered::Usage(UsageAmount::ProviderCredits { credits: 2 })
    );
}
