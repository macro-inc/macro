---
pr: 10310
title: "fix(agent-sessions): expire warm sessions whose runtime answered"
date: 2026-11-11
area: "agent-sessions"
crates:
  - "agent_session"
paths:
  - ".sqlx/query-4991028b1e85bb809c7bfafe5f159b8e8cdc916516fe124565e3e215bb658382.json"
  - ".sqlx/query-ff48ac98391df66ae4e9c5b42b475b107d0d75dc2c1f89325d8db18ac7b56259.json"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session/src/outbound/postgres/warm.rs"
severity: user-facing
source: backfilled
---

# fix(agent-sessions): expire warm sessions whose runtime answered

[#10310](https://github.com/macro-inc/macro/pull/10310), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Unclaimed warm sessions are never reaped in production. `reap_warm_sessions`
runs every 30 s on each replica and fails every time:

```
expire warm sessions
  new row for relation "agent_session" violates check constraint
  "agent_session_status_event_name_check"
```

A warm session is only handed out once its runtime answered the handshake,
so its row is at `status = 'event', status_event_name = 'acp_ready'`. The
expiry's `UPDATE agent_session SET status = 'disconnected'` keeps the event
name, which the check constraint forbids (`status = 'event'` iff an event
name is set). The batch of up to 64 rows fails as a whole, so no warm session
has expired since this shipped. Each one keeps its row, its live actor, its
in-process conversation and agent task in the harness for the life of the
process. Warm sessions never get a command worker, so the idle release does
not reach them either.

## Fix

- `PgWarmSessions::expire` clears `status_event_name` with the status, the
  same pair `status_columns` writes for `SessionStatus::Disconnected`.
- A repository test expires a warm row at `acp_ready`. The existing expiry
  test used a row still at `no_messages`, which the old query handled.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
