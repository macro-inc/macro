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
source: enriched
---

# fix(ai_usage): stop charging users for chat_rename

[#7700](https://github.com/macro-inc/macro/pull/7700), merged 2026-10-07.

## Symptom

Automatic chat and agent-session naming consumed users' AI allowance, credits, or overage.

## Root cause

`is_billable_feature` in `crates/ai_usage/src/domain/counting.rs` classified `ChatRename` as billable.

## Fix

The shared policy adds `ChatRename` to `NON_BILLABLE_AI_FEATURES`. Usage is still recorded for analytics, while admission and funding treat naming as exempt.

## How it was found

_not recorded_

## Prevention

`crates/ai_usage/src/domain/counting/test.rs` checks the exempt classification, and `crates/ai_billing/src/domain/admission/test.rs` switches its billable example to Automation.

## Prior art

- [#6997](https://github.com/macro-inc/macro/pull/6997): Earlier exclusion of free features through the shared AI billing policy.
