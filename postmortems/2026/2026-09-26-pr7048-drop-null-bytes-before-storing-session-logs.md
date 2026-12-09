---
pr: 7048
title: "fix(agents): drop null bytes before storing session logs"
date: 2026-09-26
area: "agents"
crates:
  - "agent_session"
paths:
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
severity: user-facing
source: enriched
---

# fix(agents): drop null bytes before storing session logs

[#7048](https://github.com/macro-inc/macro/pull/7048), merged 2026-09-26.

## Symptom

A session could stop and fail to wake again if its log contained a null byte.

## Root cause

The agent session log stored JSON in PostgreSQL `jsonb`, which rejects U+0000 in strings. Replaying the same frame retried the rejected insert.

## Fix

In `agent_session/src/outbound/postgres.rs`, `message_columns` strips null bytes from strings and object keys. Both single and batched inserts use that serialization.

## How it was found

_not recorded_

## Prevention

`agent_session/src/outbound/postgres/test.rs` adds `log_json_drops_null_bytes_before_it_reaches_postgres`.

## Prior art

None found.
