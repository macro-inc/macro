---
pr: 10307
title: "fix(agent-harness): leave dormant sessions out of a runtime's dial"
date: 2026-11-16
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
paths:
  - ".sqlx/query-12d1535384d8af42e0ca08336303e419bb04bc63f2a58d71ad7aaf7ddbbe5154.json"
  - ".sqlx/query-f6a7b6b9697751fa8840e9e14d6288691d4f7925111d111a2d48f68549ebe5d1.json"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/service/reattach.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_harness/src/outbound/runtime_registry.rs"
  - "crates/agent_harness/src/outbound/runtime_registry/test.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/outbound/runtime_sessions.rs"
  - "docs/runbooks/agent-harness-runtimes.md"
  - "infra/stacks/monitoring/monitors/harness-runtimes.ts"
  - "services/agent_harness_service/src/harness_bindings.rs"
  - "services/agent_harness_service/src/harness_bindings/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): leave dormant sessions out of a runtime's dial

[#10307](https://github.com/macro-inc/macro/pull/10307), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

An external runtime lists every session it still holds when it dials in, and
nothing ever removes a session from that list. One runtime had reached about
490 listed sessions, most of them untouched for over a week, and every redial
resolved and classified all of them. #10224 bounds how many a dial restores at
once and leaves idle ones lazy, but a dial still does per-session lookups for
every listed session, so the cost of a dial keeps growing with the runtime's
history.

## Fix

A listed session is dormant when it has had no server-side activity for
seven days and nothing is waiting on it. It's derived on every dial in the
query that already resolves the listing, never stored, and invisible to
users:

```
runtime session/list ──> sessions_on_harness (one query)
                           ├─ archived ───────> dropped
                           ├─ dormant ────────> counted only (reattach_dormant)
                           └─ live ───────────> dial_reattach: eager / lazy / skip
```

Activity is `GREATEST(modified_at, newest agent_session_log.created_at)`.
`modified_at` alone isn't a liveness signal, because a turn ending or a log
flush doesn't move it. The runtime's own `updatedAt` is not used. A session
is never dormant while it has any of these:

- a turn that is starting, running, stopping, blocked, or was interrupted by
  a disconnect;
- a queued prompt;
- a tool call pending approval;
- an undelivered notification;
- a current conversation.

A dormant session's next prompt or delivery reconnects it through #10224's
lazy path, so it has nothing to clear.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
