---
pr: 6919
title: "fix(ai-billing): exclude projections from metered usage"
date: 2026-09-24
area: "ai-billing"
crates:
  - "ai_billing"
  - "github"
paths:
  - ".sqlx/query-a51667f575cf4e79bfb47146b9657f8069857ea4052183dd59b7f0dbb78ed1af.json"
  - "crates/ai_billing/src/domain/ports.rs"
  - "crates/ai_billing/src/outbound/pg_usage_reader.rs"
  - "crates/ai_billing/src/outbound/pg_usage_reader/test.rs"
  - "crates/github/src/domain/models.rs"
severity: user-facing
source: enriched
---

# fix(ai-billing): exclude projections from metered usage

[#6919](https://github.com/macro-inc/macro/pull/6919), merged 2026-09-24.

## Symptom

AI projection work could count toward user allowance, credits, and overage.

## Root cause

`PgUsageReader` included projection records when totaling metered AI usage.

## Fix

Filter projection records out of metered usage in `pg_usage_reader.rs`. Keep the underlying records for cost tracking and document that split in the `UsageReader` contract.

## How it was found

_not recorded_

## Prevention

`ai_billing` usage reader tests add `ai_projection_usage_is_recorded_but_not_metered`.

## Prior art

None found.
