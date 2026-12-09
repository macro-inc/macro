---
pr: 10446
title: "fix(agents): show the live status line on code executions"
date: 2026-11-12
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/shared.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): show the live status line on code executions

[#10446](https://github.com/macro-inc/macro/pull/10446), merged 2026-11-12.

## Symptom

The code-mode transcript showed static tool or workspace labels while a live status already appeared in the Agents list.

## Root cause

`ExecuteCode` rendered separately from native tool groups, so its renderer never received the current turn status summary.

## Fix

Identify the current code execution in `AgentMessage.tsx` and read session activity in `CodeExecutionToolCall.tsx`. Show the line on the active SDK group or in the workspace card while waiting for operations.

## How it was found

_not recorded_

## Prevention

Add current-part and view coverage in `AgentMessage.test.tsx` and `component/parts/CodeExecutionToolCall.test.tsx`.

## Prior art

- [#10316](https://github.com/macro-inc/macro/pull/10316): Introduced the live status line missing from code execution views.
