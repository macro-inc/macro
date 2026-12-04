---
pr: 10468
title: "fix(agents): show code-mode steps in one tool group per segment"
date: 2026-11-12
area: "agents"
crates:
  - "agent_session"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/shared.ts"
  - "apps/web/src/features/block-agent/state/code-execution.ts"
  - "apps/web/src/features/block-agent/state/code-mode-support.ts"
  - "apps/web/src/features/block-agent/state/live-turn.ts"
  - "apps/web/src/features/block-agent/state/tool-groups.test.ts"
  - "apps/web/src/features/block-agent/state/tool-groups.ts"
  - "apps/web/src/features/block-agent/ui/ToolGroup.test.tsx"
  - "apps/web/src/features/block-agent/ui/ToolGroup.tsx"
  - "apps/web/src/features/block-agent/views/CodeExecutionPart.tsx"
  - "apps/web/src/features/block-agent/views/LiveToolGroup.test.tsx"
  - "apps/web/src/features/block-agent/views/LiveToolGroup.tsx"
  - "apps/web/src/features/block-agent/views/code-execution-record.ts"
  - "crates/agent_session/src/outbound/activity_summarizer_prompt.md"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(agents): show code-mode steps in one tool group per segment

[#10468](https://github.com/macro-inc/macro/pull/10468), merged 2026-11-12.

## Symptom

Code-mode activity showed duplicate tool groups, generic failed rows, and no live status line.

## Root cause

The renderer gave code executions their own nested group and included internal tool discovery calls in visible activity.

## Fix

Flatten execution steps into the surrounding segment's tool group in `AgentMessage.tsx`. Hide internal lookups and use visible rows to compute the count and running status.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/block-agent/component/AgentMessage.test.tsx` and the `parts/CodeExecutionToolCall.test.tsx` and `parts/ToolCallPart.test.tsx` coverage for grouping and rendering.

## Prior art

- [#10446](https://github.com/macro-inc/macro/pull/10446): It restored live status for tool executions.
- [#8384](https://github.com/macro-inc/macro/pull/8384): It introduced visible SDK operation rows.
