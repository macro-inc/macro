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
source: backfilled
---

# fix(agents): refuse agent programs answering or approving their own requests

[#10586](https://github.com/macro-inc/macro/pull/10586), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Agent runs use user credentials, so user-only authentication could let an
agent answer its own questions, decide its own reviews, or approve its own
held tool calls without a person.

## Fix

- Refuse permission and elicitation answers from program principals while
  preserving prompt and stop controls.
- Refuse HTTP review edits, submissions, and dismissals from agent runs
  before decoding the decision.
- Refuse approval and approval-and-remember for held tool calls from agent
  runs, preserving denial and cancellation with their existing access checks.
- Cover signed agent attribution and the execution header in regression
  tests, and update the interaction authorization guides.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
