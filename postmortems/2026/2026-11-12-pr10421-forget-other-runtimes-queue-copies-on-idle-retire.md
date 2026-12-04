---
pr: 10421
title: "fix(agent-harness): forget other runtimes' queue copies on idle retire"
date: 2026-11-12
area: "agent-harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/service/idle.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test/idle_release.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): forget other runtimes' queue copies on idle retire

[#10421](https://github.com/macro-inc/macro/pull/10421), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

An idle release that finds another runtime's session (Cursor, a sandboxed coder, or an external runtime such as macrod) answers `IdleRelease::OtherRuntime`, and `holds_nothing` lets the session's command worker retire. Only the `Released` path dropped the session's queue copy and `hydrated` mark. So each such session kept both, and stayed in `ahs.harness.hydrated`, for the life of the process, until it was deleted or the process restarted.

The suspected warm-session leak is not the cause. Warm preparation runs no command, so it never sets the mark, and the reaper's `Delete` sets and clears it in one command. Over 48 h in dev, `ahs.harness.hydrated` follows `ahs.harness.workers` back to 0, and never exceeds it by more than 3.

## Fix

- `service/queue.rs`: `forget_queue` drops the queue copy and the `hydrated` mark together. The other-runtime path, an idle release and a delete all use it, so the two cannot drift apart. The next command reloads the durable queue (`ensure_hydrated`).
- Test, red first (`hydrated_sessions` was 1): a sandboxed coder session runs a command, then reaches its idle timeout. Its worker retires, its runtime state and actor stay with their provider, and its mark is forgotten. Then an entry is queued in the durable store, as another replica would, and the next command here removes it, which works only if the queue was reloaded.
- `crates/agent_harness/AGENTS.md`: says the other-runtime path forgets both too, and names external runtimes.

A quiet session never has a working copy: an empty queue is never stored (`SessionQueues::replace`, `claim_next` and `remove` all drop empty entries). So the `drop_session` half of `forget_queue` is a no-op on these paths, and no test can observe it; the mark and the reload are what the test checks.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
