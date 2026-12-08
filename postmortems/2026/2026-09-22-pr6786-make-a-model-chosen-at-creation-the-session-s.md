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
source: enriched
---

# fix(agents): make a model chosen at creation the session's model

[#6786](https://github.com/macro-inc/macro/pull/6786), merged 2026-09-22.

## Symptom

A new agent session could retain the default Agent Session name when a model was selected before its first prompt.

## Root cause

`startPendingSession` issued a set-model control before the prompt. Recording that control consumed the turn on which automatic naming would run.

## Fix

Include the model in the session create request and prefer it when opening a managed session. Carry the host model preference to the runtime so the first prompt stays the first turn.

## How it was found

A reported session had no automatic rename span, while other sessions renamed.

## Prevention

Updated managed creation coverage in `crates/agent_harness/src/domain/service/test.rs`.

## Prior art

None found.
