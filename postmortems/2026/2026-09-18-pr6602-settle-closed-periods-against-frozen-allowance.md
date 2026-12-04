---
pr: 6602
title: "fix(ai_billing): settle closed periods against frozen allowance"
date: 2026-09-18
area: "ai_billing"
crates:
  - "ai_billing"
  - "macro_db_client"
paths:
  - ".sqlx/query-06ba8713577f5a927baca7d5651a9148e656512bef5b91bca3c3c68d1aa9ff18.json"
  - ".sqlx/query-474a8d45669a6879881819b8b01de343ebc1f069f7a29e45e5cf992f80ffbf9b.json"
  - "crates/ai_billing/src/domain.rs"
  - "crates/ai_billing/src/domain/models.rs"
  - "crates/ai_billing/src/domain/ports.rs"
  - "crates/ai_billing/src/domain/service.rs"
  - "crates/ai_billing/src/domain/service/test.rs"
  - "crates/ai_billing/src/outbound/pg_billing_repo.rs"
  - "crates/ai_billing/src/outbound/pg_billing_repo/test.rs"
  - "crates/macro_db_client/migrations/20260918172140_ai_billing_period_allowance.sql"
severity: user-facing
source: backfilled
---

# fix(ai_billing): settle closed periods against frozen allowance

[#6602](https://github.com/macro-inc/macro/pull/6602), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Previous-period settlement used the live included_ai_cents and billed_users, so an upgrade skipped last period's overage and a downgrade charged usage that was included. Remember the open period's allowance on each observation and settle closed periods against that freeze.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
