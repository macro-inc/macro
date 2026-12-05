---
pr: 10272
title: "fix(code-mode): hide the direct tools the SDK already covers"
date: 2026-11-12
area: "code-mode"
crates:
  - "agent_code_mode"
  - "agent_session"
  - "ai_tools"
  - "anthropic"
  - "crm"
  - "prompt"
  - "sdk"
  - "system_skills"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/src/domain/service.rs"
  - "crates/agent_session/src/inbound/toolset/coding_agents.rs"
  - "crates/ai_tools/src/test.rs"
  - "crates/anthropic/src/toolset/text_editor_code_execution.rs"
  - "crates/crm/src/domain/pipeline_workflows.rs"
  - "crates/crm/src/inbound/toolset/list_companies.rs"
  - "crates/crm/src/inbound/toolset/pipelines/create_pipeline.rs"
  - "crates/prompt/src/code_mode.rs"
  - "crates/prompt/src/mentions.rs"
  - "crates/system_skills/src/configure_agent.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/databases.md"
  - "packages/sdk/src/entities/crm/pipeline.ts"
  - "packages/sdk/src/utils/activity.test.ts"
  - "packages/sdk/src/utils/activity.ts"
  - "packages/sdk/tests/pipeline-entries.test.ts"
severity: user-facing
source: enriched
---

# fix(code-mode): hide the direct tools the SDK already covers

[#10272](https://github.com/macro-inc/macro/pull/10272), merged 2026-11-12.

## Symptom

Coding models kept calling direct tools for operations already covered by the code SDK.

## Root cause

The code-mode tool filter omitted 22 SDK-covered tools from `covered_by_code_sdk`.

## Fix

The filter in `agent_code_mode/src/domain/service.rs` includes the covered operations. Direct mode and tools with behavior the SDK cannot supply remain available, and the instructions direct code mode to corresponding SDK methods.

## How it was found

_not recorded_

## Prevention

`ai_tools/src/test.rs` checks mode-specific visibility and the four exceptions.

## Prior art

None found.
