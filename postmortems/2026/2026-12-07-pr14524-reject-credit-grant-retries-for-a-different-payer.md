---
pr: 14524
title: "fix(billing): reject credit grant retries for a different payer"
date: 2026-12-07
area: "billing"
crates:
  - "ai_billing_cli"
  - "ai_billing_core"
  - "ai_billing_inbound"
  - "ai_billing_outbound"
paths:
  - ".sqlx/query-32c4686826ed16816bc266fc9ff4088d267bb4424f356abd41649a836c74168e.json"
  - "crates/billing/ai_billing/core/src/credit_grant.rs"
  - "crates/billing/ai_billing/core/src/credit_grant/test.rs"
  - "crates/billing/ai_billing/core/src/models.rs"
  - "crates/billing/ai_billing/inbound/src/axum_router.rs"
  - "crates/billing/ai_billing/outbound/src/pg_credit_grant_repo.rs"
  - "crates/billing/ai_billing/outbound/src/pg_credit_grant_repo/test.rs"
  - "postmortems/2026/2026-12-07-pr14524-reject-credit-grant-retries-for-a-different-payer.md"
  - "tooling/ai_billing_cli/src/main.rs"
severity: internal
source: written
---

# fix(billing): reject credit grant retries for a different payer

[#14524](https://github.com/macro-inc/macro/pull/14524). Merge pending.

## Symptom

Retrying a manual credit grant after a payer change could report an account
that never received the credit.

## Root cause

The ledger deduplicated globally by grant ID. The repository returned only
whether the insert succeeded, so the service reported the currently resolved
payer even when a different payer owned the existing row.

## Fix

After a conflicting insert, compare the stored payer with the resolved
payer in the same transaction. Reject a mismatch with a typed error.

## How it was found

Review identified that the CLI displayed the payer returned by a retry even
when the existing row belonged to another account.

## Prevention

The repository regression test replays the same ID for a second payer,
asserts the typed mismatch and checks both balances. The same-payer replay
test still asserts idempotency.

## Prior art

[#7743](https://github.com/macro-inc/macro/pull/7743) classified credit replays
inside the repository transaction and preserved payer-first locking.
[#8438](https://github.com/macro-inc/macro/pull/8438) introduced global grant
ID deduplication for the operator CLI.
