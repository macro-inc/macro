---
pr: 13277
title: "fix(teammate): count an agent's calls billed to its creator in its Costs"
date: 2026-12-03
area: "teammate"
crates:
  - "ai_billing"
paths:
  - ".sqlx/query-0c34a8f299811fcbd567fccfb2baf75ae6286b34641439ef8c43b4bc92c24c71.json"
  - ".sqlx/query-450ce095b560176cf5f6ca0f6f228410972a6d9fa44332292abd9c1849d80a00.json"
  - "crates/ai_billing/AGENTS.md"
  - "crates/ai_billing/src/domain/ports.rs"
  - "crates/ai_billing/src/outbound/pg_usage_reader.rs"
  - "crates/ai_billing/src/outbound/pg_usage_reader/daily_cost.sql"
  - "crates/ai_billing/src/outbound/pg_usage_reader/test.rs"
severity: user-facing
source: enriched
---

# fix(teammate): count an agent's calls billed to its creator in its Costs

[#13277](https://github.com/macro-inc/macro/pull/13277), merged 2026-12-03.

## Symptom

New model spend disappeared from an agent's Costs pane when calls were billed to its creator.

## Root cause

In `ai_billing/src/outbound/pg_usage_reader/daily_cost.sql`, the query looked for the agent only in `user_id` while new usage identified it in `agent_user_id`.

## Fix

Combine the current attribution query with a legacy query for unattributed rows recorded directly against the agent. Aggregate both without counting unrelated creator or agent calls.

## How it was found

_not recorded_

## Prevention

Add creator-billed and legacy attribution coverage in `crates/ai_billing/src/outbound/pg_usage_reader/test.rs`.

## Prior art

None found.
