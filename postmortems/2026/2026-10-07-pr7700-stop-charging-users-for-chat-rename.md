---
pr: 7700
title: "fix(ai_usage): stop charging users for chat_rename"
date: 2026-10-07
area: "ai_usage"
crates:
  - "ai_billing"
  - "ai_usage"
  - "macro_db_client"
paths:
  - "crates/ai_billing/src/domain/admission/test.rs"
  - "crates/ai_usage/src/domain/counting.rs"
  - "crates/ai_usage/src/domain/counting/test.rs"
  - "crates/macro_db_client/src/history/upsert_history.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AI_QUOTA_ENFORCEMENT.md"
severity: user-facing
source: backfilled
---

# fix(ai_usage): stop charging users for chat_rename

[#7700](https://github.com/macro-inc/macro/pull/7700), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Automatic chat and agent-session naming (`AiFeature::ChatRename`) was classified as a billable AI feature, so every new chat's title generation consumed the user's AI allowance, prepaid credits, or overage. This moves `ChatRename` into `NON_BILLABLE_AI_FEATURES` in the `ai_usage` crate.

Because `ai_billing` reads that single policy, the change covers every path:

- `AiUsageEnforcement::should_count` now returns `false`, so the usage row is recorded for analytics but `count_usage` stays `false`.
- `BillingAdmissionService::admit` short-circuits before any billing I/O, so naming is never blocked by quota.
- `accounting_route` routes it as `ExemptFeature`, and `FundingService::authorize` refuses to fund it, matching Memory, AiProjection, CallSummary, and Dictation.

The admission calls in the DCS chat renamer and the agent-session name generator are left in place; they now return immediately like the other exempt features.

## How it was found

_not recorded_

## Prevention

- `cargo test -p ai_usage -p ai_billing --no-fail-fast` with a live `DATABASE_URL`: 64 and 235 tests pass.
- `cargo test -p macro_db_client history::upsert_history`: 3 tests pass.
- `cargo fmt --check` and the ast-grep rules from `just check` pass on the changed files. The full `just check` recipe hit an unrelated rustup component download error on this machine, so its steps were rerun by hand.
- No browser verification: the change is backend policy only, with no UI or API shape change.

## Prior art

_not recorded_
