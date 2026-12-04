---
pr: 7743
title: "fix(billing): atomically credit paid reload webhooks"
date: 2026-10-08
area: "billing"
crates:
  - "ai_billing"
paths:
  - ".sqlx/query-59cfeed91e1becaca22994e1a481dbdf9ff112bc2150f1d33590aa10d3649704.json"
  - ".sqlx/query-6892f4c0b364dc0e872a5b2f7d25f810f250f0c6538ba2ba5039028cff7cb0c9.json"
  - ".sqlx/query-6d7fde916e4f434289c7d0d58238c59fe90acc05d923b75fcf7c7946509ec22b.json"
  - ".sqlx/query-9125e357358995b562dccd6ebf9e5a4bd85f21079aef642ebe3c1beb88e5cb9b.json"
  - ".sqlx/query-e14a1cdd414be53099d0765b82256730865aaa0ba9a1f9e272851a0ca778e6c8.json"
  - "crates/ai_billing/src/domain/ports.rs"
  - "crates/ai_billing/src/domain/service.rs"
  - "crates/ai_billing/src/domain/service/test.rs"
  - "crates/ai_billing/src/outbound/pg_billing_repo.rs"
  - "crates/ai_billing/src/outbound/pg_billing_repo/test.rs"
severity: user-facing
source: backfilled
---

# fix(billing): atomically credit paid reload webhooks

[#7743](https://github.com/macro-inc/macro/pull/7743), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Paid automatic-reload webhooks previously committed the reload's `paid` status before inserting its purchased credits. If the ledger write failed, later deliveries skipped the paid row and the customer could remain charged without credits.

Resolve paid reloads in one Postgres transaction that updates the status and books the credits together. Preserve the payer-before-reload lock order and deduplicate credit issuance by Stripe invoice. The domain service now relies on this atomic repository contract.

Regression coverage forces a ledger INSERT failure, verifies the reload remains pending with no credits, and verifies a retry issues credits exactly once. Additional coverage verifies that credits already booked by the collector are not duplicated; existing duplicate and late-failure webhook coverage remains passing.

Validation:
- `cargo test -p ai_billing --quiet`: 237 tests passed against a separate local database, with `SQLX_OFFLINE` unset.
- `just check`: passed.
- Workspace-root SQLx metadata generated with `cargo sqlx prepare --workspace -- -p ai_billing --tests --quiet`.
- Hexagonal boundary checked: billing policy remains in the domain; transaction mechanics live in the Postgres adapter.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
