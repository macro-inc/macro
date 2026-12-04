---
pr: 9779
title: "fix(agent-harness): dispatch queued prompts when macrod reattaches a session"
date: 2026-11-05
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_session"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_session/src/domain/session/actors.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): dispatch queued prompts when macrod reattaches a session

[#9779](https://github.com/macro-inc/macro/pull/9779), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

When a macrod connection drops mid-turn, the session stops but its durable queue keeps the prompts that were waiting behind that turn. When macrod redials, the harness reattaches the session (`session/load`/`session/resume`) and reloads that queue, but only a turn end or a new prompt dispatches it. A reattached idle session gets neither, so its queued prompts sit there until someone prompts it again. Production traces for a stuck external Codex session showed exactly that: reattached on every dial, queue restored, no `dispatch_next` since the drop.

Two paths that close a session as "a log entry could not be persisted" (persisting the shared initialization, and persisting a tool presentation) recorded no error, so the cause of those disconnects was invisible in telemetry.

## Fix

- `reattach` answers whether it attached the session; the `Reattach` command dispatches the head of the queue when it did and no turn is running, as the resume path already does. Archived, managed and already-attached sessions are untouched.
- Both silent log-failure paths now log the underlying error with the session id.
- `crates/agent_harness/AGENTS.md` describes the drain on reattach.

Not fixed here: on the same sessions, some reattaches end the ACP handshake within microseconds without sending `session/resume`; telemetry does not show why, and the new error logs are meant to name it next time.

MACRO-4539

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
