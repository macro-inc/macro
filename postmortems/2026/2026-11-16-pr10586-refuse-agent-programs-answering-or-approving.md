---
pr: 10586
title: "fix(agents): refuse agent programs answering or approving their own requests"
date: 2026-11-16
area: "agents"
crates:
  - "agent_code_mode"
  - "agent_harness"
  - "agent_session"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/src/inbound/axum_router.rs"
  - "crates/agent_code_mode/src/inbound/axum_router/test.rs"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/inbound/tool_approvals.rs"
  - "crates/agent_harness/src/inbound/tool_approvals/test.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/control.rs"
  - "crates/agent_session/src/domain/control/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/design/acp-elicitation.md"
  - "packages/sdk/generated/agent-harness/sdk.gen.ts"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
severity: user-facing
source: enriched
---

# fix(agents): refuse agent programs answering or approving their own requests

[#10586](https://github.com/macro-inc/macro/pull/10586), merged 2026-11-16.

## Symptom

Agent runs could reach review and approval actions intended for a person.

## Root cause

User-only checks treated requests with a program principal like direct user requests because agent runs use user credentials.

## Fix

The control and review paths reject program principals for human decisions, and held-tool approval checks reject agent runs. The review route checks attribution before decoding the decision.

## How it was found

_not recorded_

## Prevention

`crates/agent_code_mode/src/inbound/axum_router/test.rs`, `crates/agent_harness/src/inbound/tool_approvals/test.rs`, and `crates/agent_session/src/domain/control/test.rs` cover the decision checks.

## Prior art

None found.
