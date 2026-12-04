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
source: enriched
---

# fix(agent-sessions): expire warm sessions whose runtime answered

[#10310](https://github.com/macro-inc/macro/pull/10310), merged 2026-11-11.

## Symptom

The warm-session reaper failed on every production run, leaving unclaimed sessions alive.

## Root cause

`PgWarmSessions::expire` changed the status to disconnected while retaining `status_event_name`. A ready session therefore violated the check tying the event status to a populated event name.

## Fix

`warm.rs` clears the event name in the same write as the status transition. This lets ready warm sessions expire without failing the rest of the batch.

## How it was found

Reaper logs repeatedly named the `agent_session_status_event_name_check` constraint.

## Prevention

`crates/agent_session/src/outbound/postgres/test.rs` adds an expiry case for a warm session already at `acp_ready`.

## Prior art

None found.
