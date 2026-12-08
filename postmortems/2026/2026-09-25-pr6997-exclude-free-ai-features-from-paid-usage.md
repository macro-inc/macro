---
pr: 6997
title: "fix(ai-billing): exclude free AI features from paid usage"
date: 2026-09-25
area: "ai-billing"
crates:
  - "ai_billing"
paths:
  - ".sqlx/query-868810c2bc77f71ff76184c0490b6e8bb39d9a2874441f48bd64947cca7280f1.json"
  - "crates/ai_billing/src/domain/models.rs"
  - "crates/ai_billing/src/domain/ports.rs"
  - "crates/ai_billing/src/outbound/pg_usage_reader.rs"
  - "crates/ai_billing/src/outbound/pg_usage_reader/test.rs"
severity: user-facing
source: enriched
---

# fix(ai-billing): exclude free AI features from paid usage

[#6997](https://github.com/macro-inc/macro/pull/6997), merged 2026-09-25.

## Symptom

Memory, call summaries, and dictation could consume paid AI allowances or credits.

## Root cause

The billed usage reader excluded projections only.

## Fix

`ai_billing/src/domain/models.rs` defines the nonbillable feature set. `pg_usage_reader.rs` excludes it from metering and keeps provider cost records.

## How it was found

_not recorded_

## Prevention

`crates/ai_billing/src/outbound/pg_usage_reader/test.rs` covers mixed and free-only usage.

## Prior art

- [#6919](https://github.com/macro-inc/macro/pull/6919): introduced the projection exclusion extended here.
