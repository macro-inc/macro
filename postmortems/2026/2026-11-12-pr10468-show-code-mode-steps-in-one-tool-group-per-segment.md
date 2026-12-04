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
source: backfilled
---

# fix(agents): show code-mode steps in one tool group per segment

[#10468](https://github.com/macro-inc/macro/pull/10468), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

A code-mode agent turn showed "Called 4 tools" for the agent's own tool lookups, then a separate "Calling 7 tools" group of identical generic rows, one shouting a red "Failed", and no live status line. People must never see that the agent writes and runs code.

## Fix

- One tool group per turn segment. A code execution joins its segment's group and shows only its observed steps as rows; the program, its card and its own nested group are gone.
- Tool lookups (`SearchTools`, `LoadTools`, `DescribeCodeTools`, `ReadCodeDocs`) are hidden and not counted (`state/code-mode-support.ts`, shared with the in-flight code-mode leak work).
- The group counts the steps people see: shown calls plus each program's steps, from the same execution record its rows use.
- Running: the live status line (or "Using N tools") with the step count. Settled: one collapsed "Used N tools" that expands to the steps.
- A group with a program never opens on its own, so a step that failed and was recovered from shows only inside the expanded list. Ordinary tool runs keep opening their window as before.
- The status-line prompt forbids code, script, program, SDK, request and tool-lookup wording (takes effect when the harness deploys).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`
- `apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.test.tsx`
- `apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx`
- `apps/web/src/features/block-agent/state/tool-groups.test.ts`
- `apps/web/src/features/block-agent/ui/ToolGroup.test.tsx`
- `apps/web/src/features/block-agent/views/LiveToolGroup.test.tsx`

## Prior art

_not recorded_
