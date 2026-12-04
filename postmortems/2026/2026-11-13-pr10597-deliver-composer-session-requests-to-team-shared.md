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
source: backfilled
---

# fix(webhook): deliver composer session requests to team-shared runtimes

[#10597](https://github.com/macro-inc/macro/pull/10597), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

A session started from the composer for an agent that runs on its own machine is created by that machine: the service publishes a session-requested trigger and waits for macrod to open the session. macrod receives triggers over the webhook event stream, which authenticates as its harness's owner and opens team-scoped whenever the harness is shared with a team. The requested trigger was addressed only to the requester, matched as a personal workspace, so:

- on a team-scoped stream it never matched, even for the owner, and
- a request from any teammate other than the harness owner never matched the owner's stream.

The trigger was dropped without a log, and the create waited out its three-minute timeout before answering "this agent's machine did not open the session".

This came in with #6844 (composer-started sessions for macrod agents) together with team-shared harnesses. Every team-shared macrod is affected; Macro computers always are, because their harness is always shared with the team and owned by the buyer. Found while recording #10186's end-to-end proof.

## Fix

- A `StreamAudience::Person` matches only the subscriber whose authenticated user id it names, whatever the stream's scope. The requester's own requests use it.
- `AgentSessionRequestedEvent` gains `runtime_user`, the owner of the harness the bot is bound to now (from `agent_configs.harness_id`; none for an unbound bot or a deleted harness). agent_harness_service fills it when it publishes, and the live stream also delivers the request to that user. Persisted webhooks keep the requester alone, and `TriggerAudience::requester` is unchanged. Older events without the field still decode.
- Bot and binding filters still apply on top, so other members of a team stream never receive another person's request.
- Tests: the requester's team stream receives the request, a teammate's team stream does not, the requester's user stream still does, a teammate's request reaches the runtime owner's team stream, and a third member's team stream does not get it.

Deploy: document_storage_service (the stream) and agent_harness_service (the producer). macrod only gains the field in its pattern.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
