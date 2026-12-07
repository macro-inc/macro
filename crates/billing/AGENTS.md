# crates/billing

Billing: AI usage metering and quota admission (`ai_usage`, `ai_billing`, which talks to Stripe), the ledger for metered use that is not a model call (`usage_ledger`), the Stripe event inbox, and referrals.

Layer: `domain` in [`.config/layers.toml`](../../.config/layers.toml), which
lists what this group may depend on. `cargo x deps` reports edges that break it.

Crates: [`ai_admission`](ai_admission/AGENTS.md), [`ai_billing`](ai_billing/AGENTS.md), [`ai_usage`](ai_usage/AGENTS.md), [`metering_core`](metering_core/AGENTS.md), [`referral`](referral/), [`stripe_inbox`](stripe_inbox/AGENTS.md), [`teammate_billing`](teammate_billing/AGENTS.md), [`usage_ledger`](usage_ledger/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate and layer, and this group's notes, are in [README.md](README.md).
