---
pr: 10452
title: "fix(agent-sessions): start operator-run agents with a prompt from code mode"
date: 2026-11-12
area: "agent-sessions"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
  - "agent_session"
  - "ai_tools"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/createAgentSessionRequest.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/createAgentSessionRequestPrompt.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_code_mode/src/domain/service.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/ai_tools/src/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "services/agent_harness_service/src/api.rs"
  - "services/agent_harness_service/src/external_session_requests.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(agent-sessions): start operator-run agents with a prompt from code mode

[#10452](https://github.com/macro-inc/macro/pull/10452), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

`macro.agentSessions.createManaged` answered 422 when given a prompt for an agent that runs on its operator's machine. Code mode could not start those agents with a task, while the direct `CreateAgentSession` and `DispatchCodingAgent` tools could.

## Fix

- `POST /agent-sessions`: once the operator's runtime opens the requested session, the first prompt goes to it through the session's control path, as the owner and under the caller's prompt id. The tools deliver theirs the same way. If the prompt is refused, the create fails. A create without a prompt still sends nothing, and the composer keeps prompting through `/control`.
- `CreateSessionState` takes the control recipient, which is the harness, wired in `agent_harness_service`.
- `CreateAgentSession` joins `covered_by_code_sdk`, so code mode hides it next to `DispatchCodingAgent`.
- Regenerated the `prompt` field's doc in the OpenAPI spec and in the clients generated from it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
