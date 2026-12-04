---
pr: 10597
title: "fix(webhook): deliver composer session requests to team-shared runtimes"
date: 2026-11-13
area: "webhook"
crates:
  - "agent_harness_service"
  - "agent_trigger"
  - "coding_agent_worker"
  - "harnesses"
  - "webhook"
paths:
  - ".sqlx/query-2b173d81fff3179d1c17771d6b532d7f8562e6d0d82ebd2be423a9a29b3039cd.json"
  - "crates/agent_trigger/src/domain/broker_events.rs"
  - "crates/coding_agent_worker/src/trigger.rs"
  - "crates/harnesses/src/outbound/pg_harness_repo.rs"
  - "crates/webhook/src/domain/ingestion/stream.rs"
  - "crates/webhook/src/domain/ingestion/test.rs"
  - "crates/webhook/src/domain/stream.rs"
  - "crates/webhook/src/domain/stream/test.rs"
  - "services/agent_harness_service/src/external_session_requests.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/routine_sessions.rs"
severity: user-facing
source: enriched
---

# fix(webhook): deliver composer session requests to team-shared runtimes

[#10597](https://github.com/macro-inc/macro/pull/10597), merged 2026-11-13.

## Symptom

Starting a session for a team-shared native agent could time out with a message that its machine did not open the session.

## Root cause

The request event targeted the requester as a personal workspace. The runtime subscribed as the harness owner on a team-scoped stream and could miss the event.

## Fix

Add `runtime_user` to `AgentSessionRequestedEvent` and populate it from the bound harness. Address session requests to the requester and runtime owner across stream scopes, with bot and binding filters still applied.

## How it was found

_not recorded_

## Prevention

Stream tests cover delivery to the requester and runtime owner across scopes and exclusion of unrelated teammates.

## Prior art

- [#6844](https://github.com/macro-inc/macro/pull/6844): introduced the request dispatch path that missed team-scoped runtime streams.
