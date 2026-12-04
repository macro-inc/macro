---
pr: 13231
title: "fix(agent-session): keep an ended turn from reading as running"
date: 2026-12-03
area: "agent-session"
crates:
  - "agent_session"
paths:
  - ".sqlx/query-b78ac57b835cba930861a3a2ede47198ad602826d0d883a95c9826129ce78155.json"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session/src/testing.rs"
severity: user-facing
source: enriched
---

# fix(agent-session): keep an ended turn from reading as running

[#13231](https://github.com/macro-inc/macro/pull/13231), merged 2026-12-03.

## Symptom

An ended agent turn could leave the Agents list working indicator running long after an approval denial or agent error.

## Root cause

Writers without a session claim could project a turn state from a fold of an older log and overwrite a newer projection.

## Fix

Append through `create_projected_if_current` under a session row lock. Recompute the fold on conflict and append without a projection if the retry limit is exhausted.

## How it was found

_not recorded_

## Prevention

Added projection coverage in `agent_session/src/domain/service/test.rs` and `agent_session/src/outbound/postgres/test.rs`.

## Prior art

None found.
