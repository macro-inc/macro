---
pr: 6786
title: "fix(agents): make a model chosen at creation the session's model"
date: 2026-09-22
area: "agents"
crates:
  - "agent_harness"
  - "agent_session"
  - "coding_agent_worker"
  - "cursor_cloud_agents"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/createAgentSessionRequest.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/createAgentSessionRequestModel.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/agent_harness/src/testing/helpers/containers.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/coding_agent_worker/src/dispatch.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test/artifacts.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test/fold.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test/working_branches.rs"
  - "crates/cursor_cloud_agents/src/inbound/acp/test.rs"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "packages/sdk/src/entities/agent-sessions/agent-session.ts"
severity: user-facing
source: backfilled
---

# fix(agents): make a model chosen at creation the session's model

[#6786](https://github.com/macro-inc/macro/pull/6786), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

The pick travelled as a control. `startPendingSession` created the session, sent `setModel`, then sent the first prompt. A set-model is folded through `record_control`, which opens a turn of its own, so the prompt that followed arrived as turn 1 — and automatic naming fires only on a session's first turn. Nothing reports it: the rename is spawned detached, and its absence is silence.

## Fix

- **The model rides the create.** `CreateAgentSessionRequest.model` on the managed shape (refused on the external shape — an external runtime's model is its operator's), `OpenManagedSession.model` preferred over the persona's, so the row holds the choice from the moment it exists. Choosing a model *during* a session is still a control and still reads as one in the transcript.
- **Cursor gets the slot it was missing.** Its wrapper has carried a per-session model since sessions could be resumed — no Cursor API sets a session's model, so the id is resolved against `GET /v1/models` and passed per run, and the row's projected column comes back at resume as the preference to re-resolve. It just had nowhere to put a *fresh* session's pick. `with_host_model` is that slot, and `restored_model_id` collapses into it: one preference, seeded the same way new or resumed.
- **The naming guard keys on "has anyone spoken yet"** rather than on the next turn's number. The frontend was not the only way a control reached turn 0 — macrod's attach selects its model during the handshake, so a macrod session with an override lost its name with no client involved.

## How it was found

_not recorded_

## Prevention

`agent_session` 257, `agent_harness` 269, `cursor_cloud_agents` 201, all green; `resolve-session-id` frontend tests updated (the create now carries the model and the prompt is the only control sent). New regressions pinned: a set-model before the first prompt still names the session, and a model chosen at creation lands on the row. `MockContainerManager` gained `first_spawned()` so the new test awaits the sandbox instead of spinning on `spawned()`.

Not exercised in a browser — the local stack here has no Cursor key wired; worth a click-through on dev before merge.

## Prior art

_not recorded_
