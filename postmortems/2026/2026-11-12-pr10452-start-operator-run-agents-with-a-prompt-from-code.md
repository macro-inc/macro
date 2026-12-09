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
source: enriched
---

# fix(agent-sessions): start operator-run agents with a prompt from code mode

[#10452](https://github.com/macro-inc/macro/pull/10452), merged 2026-11-12.

## Symptom

Creating an operator-run managed agent session with an initial prompt returned HTTP 422 through code mode.

## Root cause

The HTTP creation path did not dispatch an initial prompt through the operator session control recipient, even though direct tools supported it.

## Fix

Wire the control recipient into `CreateSessionState` and deliver the initial prompt after the operator runtime opens the session. Mark `CreateAgentSession` as covered by the SDK in `agent_code_mode/src/domain/service.rs`.

## How it was found

_not recorded_

## Prevention

Update session create tests in `crates/agent_session/src/inbound/axum_router/test.rs` and code-mode tool coverage in `crates/ai_tools/src/test.rs`.

## Prior art

- [#10272](https://github.com/macro-inc/macro/pull/10272): Established hiding of direct tools covered by the code-mode SDK.
