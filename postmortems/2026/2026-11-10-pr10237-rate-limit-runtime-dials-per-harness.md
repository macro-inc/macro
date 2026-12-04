---
pr: 10237
title: "fix(agent-harness): rate-limit runtime dials per harness"
date: 2026-11-10
area: "agent-harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/inbound/runtime_gateway.rs"
  - "crates/agent_harness/src/inbound/runtime_gateway/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): rate-limit runtime dials per harness

[#10237](https://github.com/macro-inc/macro/pull/10237), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Every accepted runtime dial costs its replica an ACP handshake, `session/list`, and a reattach of each listed session. A harness stuck in a redial loop repeats all of that on every dial, which is enough to starve a replica.

## Fix

- `GET /runtime/ws` gives each authenticated harness a per-replica, in-memory `DialBudget`: 6 dials a minute, spent as a burst or one every 10 s (a generic cell rate algorithm, one `Instant` per harness). Further dials are refused before the upgrade with `429 Too Many Requests` and `Retry-After` in whole seconds. A refused dial spends no budget, and neither does an unauthenticated one.
- Memory is bounded. Past 10,000 tracked harnesses, the budget drops the ones back at full budget. If every tracked harness is still spent, it admits the new one untracked rather than refusing it.
- The handler runs in an `agent.runtime.dial` span with `harness`, `agent.runtime.dial_outcome` (`accepted` / `rate_limited`) and `agent.runtime.dial_retry_after_seconds`. A refusal logs one `warn!`. The upgraded connection's work stays inside that span.
- macrod needs no change. It already treats a 429 as retryable on its own exponential backoff (1 s doubling to 30 s), so it does not hot-loop, though it does not read `Retry-After`.
- `crates/agent_harness/AGENTS.md` documents the budget.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
