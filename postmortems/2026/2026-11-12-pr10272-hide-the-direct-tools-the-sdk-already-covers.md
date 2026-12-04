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
source: backfilled
---

# fix(code-mode): hide the direct tools the SDK already covers

[#10272](https://github.com/macro-inc/macro/pull/10272), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Code-mode sessions still saw 22 direct tools whose work the SDK already does: CRM companies and contacts, pipelines, initiatives, agents, `CreateDocument`, `UpdateSharing` and `SaveDatabaseQuery`. Models kept calling them directly instead of using `ExecuteCode`.

## Fix

- `covered_by_code_sdk` ([service.rs](https://github.com/macro-inc/macro/blob/wolf/hide-covered-tools/crates/agent_code_mode/src/domain/service.rs)) now lists them, each next to the SDK method that replaces it. I checked each tool's arguments against its method in `packages/sdk`.
- Four tools stay direct:
  - `CreatePipeline`: the SDK's `macro.crm.pipelines.create()` takes no `stages` or `fields`.
  - `ListAgentUpdates`: its result renders the answer cards the user responds on.
  - `RenderCanvas`: an `ExecuteCode` result cannot carry an image to the model.
  - `CreateAgentSession`: `macro.agents.createManaged()` refuses a prompt for an agent that runs on its operator's machine.
- The code-mode prompt no longer names the Word and PowerPoint tools as direct tools. Code mode already hides them.
- The `ai_tools` tests check that the new tools are hidden in code mode and still offered in direct mode, and that the four exceptions stay offered.
- Tool descriptions, the ConfigureAgent skill and the agent guide name the SDK replacement where a direct tool is absent.
- The SDK pipeline entry writes (`addRecords`, `updateEntries`, `removeRecords`) read the pipeline before writing, so a failed read cannot hide a committed write that a retry would repeat.


- In code mode, an SDK call made without options (`macro.crm.pipelines.list()`, `macro.crm.settings()`) threw `Cannot read properties of undefined (reading 'headers')` while adding the verb header ([activity.ts](https://github.com/macro-inc/macro/blob/wolf/hide-covered-tools/packages/sdk/src/utils/activity.ts)). `pipelines.list()` replaces `ListPipelines`, which this PR hides, so missing options now count as empty.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/src/utils/activity.test.ts`
- `packages/sdk/tests/pipeline-entries.test.ts`

## Prior art

_not recorded_
