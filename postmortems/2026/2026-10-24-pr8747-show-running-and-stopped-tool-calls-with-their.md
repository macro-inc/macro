---
pr: 8747
title: "fix(agents): show running and stopped tool calls with their own label"
date: 2026-10-24
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/CodeExecutionToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ElicitationPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/shared.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/AgentSessionActions.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/BaseTool.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/BookingLinks.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/CalendarTools.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/CodingAgents.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/GenerateImage.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/GenerateImage.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Spreadsheet.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Tool.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ToolRenderer.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/handler.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): show running and stopped tool calls with their own label

[#8747](https://github.com/macro-inc/macro/pull/8747), merged 2026-10-24.

## Symptom

A running or stopped tool call showed its internal name, then could change labels after completion.

## Root cause

`MacroToolCall` used the generic summary row for running and stopped calls even when their arguments matched a renderer.

## Fix

Route registered calls with valid arguments through their tool renderer. Pass the running or stopped state so the tool retains its name and icon throughout.

## How it was found

_not recorded_

## Prevention

Updated running and stopped call coverage in `MacroToolCall.test.tsx` and `ToolCallPart.test.tsx`.

## Prior art

- [#8741](https://github.com/macro-inc/macro/pull/8741): Applied the registered renderer's label and icon to failed calls.
