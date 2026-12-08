//! Metering: the usage a provider reported during a call, folded by the
//! gateway's rule into what the call is billed, or a typed reason it is not.

use ai_usage_core::UsageAmount;

#[cfg(test)]
mod test;

/// One usage report the adapter's parser read from the provider's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsageObservation {
    /// The usage the report states.
    pub amount: UsageAmount,
    /// Whether the provider sends it once its answer is complete.
    pub terminal: bool,
}

/// How a gateway folds its reports into one bill. Each gateway keeps the rule
/// it has today, so moving it onto the core changes no bill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum MeterRule {
    /// The latest report stands, whether or not the answer finished; all-zero
    /// usage is not billed. The Anthropic gateway.
    LastWriteWins,
    /// Only a terminal report bills. The OpenAI, Gemini and Fireworks
    /// gateways.
    TerminalOnly,
    /// Reports add up. Speech.
    Accumulate,
    /// The latest report stands; a call that reported nothing bills this
    /// many provider credits. Web search.
    Floor {
        /// Credits billed when no usage was reported.
        credits: u64,
    },
}

/// The reports seen so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UsageSoFar {
    /// The latest report, or under [`MeterRule::Accumulate`] their sum.
    pub latest: Option<UsageAmount>,
    /// Whether a terminal report arrived.
    pub terminal: bool,
}

impl UsageSoFar {
    /// Take in `observation` under `rule`.
    #[must_use]
    pub fn observe(&self, rule: MeterRule, observation: &UsageObservation) -> Self {
        let latest = match (rule, &self.latest) {
            (MeterRule::Accumulate, Some(sum)) => Some(add(sum, &observation.amount)),
            _ => Some(observation.amount),
        };
        Self {
            latest,
            terminal: self.terminal || observation.terminal,
        }
    }
}

/// How the call ended, for metering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum CallEnd {
    /// The provider ended its answer.
    Finished,
    /// The answer broke before the provider ended it.
    Broke,
    /// The call was cut off: its drain ran out, or the service stopped.
    CutOff,
}

/// Why a forwarded call bills nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum UnmeteredReason {
    /// The answer broke or was cut off before its usage arrived.
    Interrupted,
    /// The provider finished without reporting usage.
    NotReported,
    /// The provider reported no usage at all.
    ZeroUsage,
}

/// What a forwarded call bills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metered {
    /// This usage, priced by the sink.
    Usage(UsageAmount),
    /// Nothing, for this reason.
    Unmetered(UnmeteredReason),
}

/// What a call that ended as `end` bills under `rule`, given what it saw.
pub fn meter(rule: MeterRule, seen: &UsageSoFar, end: CallEnd) -> Metered {
    let missing = match end {
        CallEnd::Finished => UnmeteredReason::NotReported,
        CallEnd::Broke | CallEnd::CutOff => UnmeteredReason::Interrupted,
    };
    match (rule, &seen.latest) {
        (MeterRule::TerminalOnly, Some(amount)) if seen.terminal => Metered::Usage(*amount),
        (MeterRule::TerminalOnly, _) => Metered::Unmetered(missing),
        (MeterRule::LastWriteWins, Some(amount)) if is_zero(amount) => {
            Metered::Unmetered(UnmeteredReason::ZeroUsage)
        }
        (
            MeterRule::LastWriteWins | MeterRule::Accumulate | MeterRule::Floor { .. },
            Some(amount),
        ) => Metered::Usage(*amount),
        (MeterRule::Floor { credits }, None) => {
            Metered::Usage(UsageAmount::ProviderCredits { credits })
        }
        (MeterRule::LastWriteWins | MeterRule::Accumulate, None) => Metered::Unmetered(missing),
    }
}

fn is_zero(amount: &UsageAmount) -> bool {
    match amount {
        UsageAmount::Tokens {
            input,
            output,
            cache_read,
            cache_write,
        } => *input == 0 && *output == 0 && *cache_read == 0 && *cache_write == 0,
        UsageAmount::Audio { duration } => duration.is_zero(),
        UsageAmount::ProviderCredits { credits } => *credits == 0,
    }
}

/// `sum` plus `more`. Reports of another kind than the sum replace it: a
/// gateway reports one kind.
fn add(sum: &UsageAmount, more: &UsageAmount) -> UsageAmount {
    match (sum, more) {
        (
            UsageAmount::Tokens {
                input,
                output,
                cache_read,
                cache_write,
            },
            UsageAmount::Tokens {
                input: more_input,
                output: more_output,
                cache_read: more_cache_read,
                cache_write: more_cache_write,
            },
        ) => UsageAmount::Tokens {
            input: input.saturating_add(*more_input),
            output: output.saturating_add(*more_output),
            cache_read: cache_read.saturating_add(*more_cache_read),
            cache_write: cache_write.saturating_add(*more_cache_write),
        },
        (UsageAmount::Audio { duration }, UsageAmount::Audio { duration: more }) => {
            UsageAmount::Audio {
                duration: duration.saturating_add(*more),
            }
        }
        (
            UsageAmount::ProviderCredits { credits },
            UsageAmount::ProviderCredits { credits: more },
        ) => UsageAmount::ProviderCredits {
            credits: credits.saturating_add(*more),
        },
        (_, more) => *more,
    }
}
