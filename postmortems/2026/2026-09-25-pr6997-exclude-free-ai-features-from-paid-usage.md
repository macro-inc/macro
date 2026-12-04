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
source: backfilled
---

# fix(ai-billing): exclude free AI features from paid usage

[#6997](https://github.com/macro-inc/macro/pull/6997), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Follow the existing AI projection pattern: retain provider cost records without charging for memory, projections, call summaries, or Whispr dictation.
- Keep AI editing and direct AI conversations billable; leave other features unchanged.
- Define the policy in the billing domain, update the usage reader, and regenerate SQLx metadata.
- Add regression coverage for mixed paid/free, free-only, and unpriced usage.

## How it was found

_not recorded_

## Prevention

- `cargo test -p ai_billing`: 66 tests passed, SQLX_OFFLINE unset.
- `just check`: passed.
- Workspace SQLx preparation passed on the host toolchain with an explicit Clang include path (Nix unavailable).

Task: MACRO-3658 — correct ai usage charging
Macro task ID: `01a0d990-9d53-7d66-b0f3-dca815dbcbf6`

## Prior art

_not recorded_
