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
source: backfilled
---

# fix(teammate): count an agent's calls billed to its creator in its Costs

[#13277](https://github.com/macro-inc/macro/pull/13277), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

An agent teammate's model calls are now billed to its creator: `ai_usage.user_id` is the creator and `agent_user_id` is the agent. The agent's Costs pane still read `user_id = agent`, so new spend no longer showed there.

## Fix

- `daily_cost.sql` now sums two sets of rows:
  - the agent's calls billed to its creator, matched by `agent_user_id`;
  - its older calls recorded as its own, where `user_id = agent` and `agent_user_id IS NULL`.
- The two sets are joined with `UNION ALL`, so each keeps its own index.
- The Costs pane still shows spend only.
- A new test covers which rows count:
  - **Counted:** calls billed to the creator and older calls recorded under the agent.
  - **Not counted:** the creator's own calls and another agent's calls.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
