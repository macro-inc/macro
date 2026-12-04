---
pr: 10490
title: "fix(agent-harness): cap the sessions a runtime's dial restores at once"
date: 2026-11-16
area: "agent-harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/reattach.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_harness/src/testing/helpers/agent.rs"
  - "docs/runbooks/agent-harness-runtimes.md"
severity: user-facing
source: backfilled
---

# fix(agent-harness): cap the sessions a runtime's dial restores at once

[#10490](https://github.com/macro-inc/macro/pull/10490), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

A dial restores every listed session active in the last hour. A runtime with hundreds of recently active sessions restores all of them on each dial, and only the shared concurrency limit paces that, not how many there are.

## Fix

- `dial_reattach` classifies each listed session as `Required` (a command in flight, an unfinished turn, or queued prompts), `Recent(last_activity)` (active within the hour, by `modified_at` or the listing's `updatedAt`), `Lazy` or `Skip`.
- A dial classifies every session first (lookups bounded by `REATTACH_CONCURRENCY`), then restores all `Required` sessions and fills the rest of `MAX_EAGER_PER_DIAL` (50) with the most recently active `Recent` ones. The others bind on their next prompt or delivery through the existing reconnect path.
- When `Required` sessions alone exceed the cap they are all restored and the dial logs a warning.
- `ReattachReport` and the `agent.runtime.reattach` span add `capped` (recent but left lazy by the cap) and `required` (restored regardless of the cap). Dormant sessions never count.
- `crates/agent_harness/AGENTS.md` and the runtime runbook describe the cap and the new fields.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
