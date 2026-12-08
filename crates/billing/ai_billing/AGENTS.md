# ai_billing

Meters and charges AI usage: plan allowances, prepaid credits and post-paid
overage, priced at provider cost (plus markup for overage). Read the `src/lib.rs`
doc comment (pricing model, unit split) before touching any number. Admission
(`core/src/admission.rs`) is the pre-call gate; `outbound/src/stripe_gateway.rs`
is the only place Stripe is called. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p ai_billing_core -p ai_billing_inbound -p ai_billing_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- Usage is cost cents; credits, charges, caps and packs are customer cents.
  Only `AiPricing`'s conversions cross that boundary; never multiply or compare
  the two directly.
- Pricing numbers come from mandatory Doppler values (`src/config.rs`), built
  once at startup; never hardcode one.
- Per-call token and cost tracking belongs to `ai_usage`; this crate reads it
  through `pg_usage_reader.rs` and never recomputes it.
- `pg_usage_reader/daily_cost.sql` (an agent teammate's cost per UTC day)
  repeats `usage.sql`'s cost expression and fallback prices: change the two
  together. It reads calls billed to the creator (`agent_user_id`) plus older
  calls recorded as the agent's own (`agent_user_id` NULL), and charges no one.
- `ai_credit_reload` holds both card-on-file charges: `kind = 'automatic'`
  reloads and `kind = 'purchase'` one-time buys. Both count against the payer's
  monthly limit; retries, orphan sweeps and auto-reload suspension stay scoped
  to `automatic`.
- A voided purchase is `failed` with `stripe_invoice_id` cleared, so limit,
  retry and sweep queries (which count failed rows only with an invoice)
  ignore it without a separate status.
- The invite reward (`core/src/invite_reward.rs`) is $10 prepaid credit for a
  paid user's payer, or +$10 monthly free allowance (capped at +$50,
  `ai_free_allowance_bonus`) for a free user.
- Operator credit grants go through [`ai-billing`](cli/AGENTS.md).
- Live usage (`core/src/realtime.rs`): a billing write that moves anyone's
  position announces it after commit (`announce_payer`, `UsageChange::Seat`)
  on the `ai_usage_changed` NOTIFY channel, or live meters stay stale. Credit
  grants and invite rewards announce nothing yet. Pushes are computed without
  settling. Its load bounds (payer-only subscribe, spread first reads, the 5 s
  teammate gap, `SharedUsageReads`, spread rereads after a missed stretch) are
  deliberate; keep them when changing what wakes a subscription.
