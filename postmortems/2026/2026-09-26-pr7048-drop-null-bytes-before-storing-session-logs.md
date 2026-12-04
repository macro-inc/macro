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
source: backfilled
---

# fix(agents): drop null bytes before storing session logs

[#7048](https://github.com/macro-inc/macro/pull/7048), merged 2026-09-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Postgres `jsonb` rejects U+0000 (`unsupported Unicode escape sequence`). Agent session logs are stored as `jsonb`, and a failed insert stops the session. A frame that contains a null byte then fails again on every `session/load` replay, so the session cannot be woken.

`message_columns` now strips U+0000 from every string, including object keys, before either the single-frame or batched insert.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
