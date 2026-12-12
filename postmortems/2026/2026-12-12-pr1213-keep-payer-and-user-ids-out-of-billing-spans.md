---
pr: 1213
title: "fix(ai-billing): keep payer and user ids out of billing spans"
date: 2026-12-12
area: "observability"
crates:
  - "ai_billing_core"
  - "ai_billing_inbound"
  - "ai_billing_outbound"
paths:
  - "Cargo.lock"
  - "crates/billing/ai_billing/core/Cargo.toml"
  - "crates/billing/ai_billing/core/src/service.rs"
  - "crates/billing/ai_billing/core/src/service/test.rs"
  - "crates/billing/ai_billing/inbound/src/axum_router.rs"
  - "crates/billing/ai_billing/outbound/src/entitlement.rs"
  - "crates/billing/ai_billing/outbound/src/pg_billing_repo.rs"
  - "crates/billing/ai_billing/outbound/src/stripe_gateway.rs"
  - "deny.toml"
  - "postmortems/2026/2026-12-12-pr1213-keep-payer-and-user-ids-out-of-billing-spans.md"
severity: user-facing
source: written
---

# fix(ai-billing): keep payer and user ids out of billing spans

[#1213](https://github.com/macro-inc/macro-internal/pull/1213), opened 2026-12-12.

## Symptom

The billing service spans (`check_allowance`, `snapshot`, `settle`, plan,
overage, reload and credit changes), the entitlement lookup, the credit
purchase reservation, the Stripe charge spans and five billing HTTP handlers
exported the caller's or payer's email address. `entitlement` and
`check_allowance` run on every AI request.

## Root cause

A `MacroUserIdStr` prints the email address by `Display` and `Debug`.
`#[tracing::instrument(skip(self))]` recorded the user argument, and the
settlement, Stripe and handler spans named it as a `payer` or `user_id` field.

## Fix

Skip the identity arguments and drop the `payer` and `user_id` fields; the
request span already carries the opaque principal id.

## How it was found

A security audit of spans against `.agents/rules/observability.md`.

## Prevention

A test exports the service spans to memory and fails if any attribute holds
an address. The repo-wide ast-grep rules from
[#1208](https://github.com/macro-inc/macro-internal/pull/1208) cover these
crates once their `ignores` entries are dropped.

## Prior art

- [#1208](https://github.com/macro-inc/macro-internal/pull/1208) `postmortems/2026/2026-12-12-pr1208-keep-user-ids-out-of-agent-tool-and-code-mode-skill-spans.md`: same leak in agent tool spans; adds the rules with a shrinking ignore list.
- [#11163](https://github.com/macro-inc/macro/pull/11163) `postmortems/2026/2026-11-18-pr11163-keep-user-email-addresses-out-of-spans-and-logs.md`: `MacroUserIdStr` prints the address, so `#[instrument]` must skip identity arguments.
- [#11784](https://github.com/macro-inc/macro/pull/11784) `postmortems/2026/2026-11-21-pr11784-record-the-opaque-user-id-on-import-spans-not-the.md`: record the opaque id instead of the email-bearing one.
