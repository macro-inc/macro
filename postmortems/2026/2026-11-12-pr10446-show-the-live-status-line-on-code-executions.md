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
source: backfilled
---

# fix(agents): show the live status line on code executions

[#10446](https://github.com/macro-inc/macro/pull/10446), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

In code mode the session window never showed the live status line from #10316. `ExecuteCode` calls render their own view instead of joining a tool group, so the window kept "Calling 1 tool" and "Working in your workspace…" while the line showed only under the session's row in the Agents list.

## Fix

- The transcript marks the call the open turn is in (the newest step, with at most thinking after it), the same rule native tool groups already use for the line.
- A code execution so marked takes the session's line on its SDK-operation group (the peek), or in place of the workspace card's "Working in your workspace…" before any operation is observed.
- Settled turns and programs the turn has moved past keep their counts.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`
- `apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.test.tsx`

## Prior art

_not recorded_
