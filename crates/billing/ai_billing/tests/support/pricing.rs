//! Test pricing for adapter and composition suites using the public constructors.

use ai_billing_core::{AiPricing, IncludedAllowanceCents, OverageMarkupPercent, PlanAllowances};

pub(crate) fn pricing() -> AiPricing {
    AiPricing::new(
        PlanAllowances {
            free: IncludedAllowanceCents::new(500).unwrap(),
            premium: IncludedAllowanceCents::new(2_000).unwrap(),
            business: IncludedAllowanceCents::new(4_000).unwrap(),
            max: IncludedAllowanceCents::new(10_000).unwrap(),
        },
        OverageMarkupPercent::new(5).unwrap(),
    )
}
