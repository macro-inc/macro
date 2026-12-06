---
pr: 8741
title: "fix(agents): show a failed tool call with its own label, icon and reason"
date: 2026-10-24
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/AgentSessionActions.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/BaseTool.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/BookingLinks.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/CalendarTools.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/CalendarTools.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Canvas.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/CodingAgents.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Forms.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/GenerateImage.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ImportTools.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/LoadTools.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Presentation.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/SearchTools.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/SendConfirmedEmail.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/SendConfirmedEmail.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/SendEmail.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Spreadsheet.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/TextEditorCodeExecution.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/ToolRenderer.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/WebFetch.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/WebSearch.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/handler.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): show a failed tool call with its own label, icon and reason

[#8741](https://github.com/macro-inc/macro/pull/8741), merged 2026-10-24.

## Symptom

A failed agent tool call showed a raw name and generic icon and hid the failure reason.

## Root cause

In `MacroToolCall.tsx`, failures bypassed the registered renderer and used a summary card.

## Fix

Send failed calls through the registered renderer with `ToolErrorContext`. Let `BaseTool` disclose the reason when present while retaining the tool-specific label and icon.

## How it was found

Observed in development while verifying a calendar tool change.

## Prevention

Cover failed-call rendering in `MacroToolCall.test.tsx` and `ToolCallPart.test.tsx`.

## Prior art

None found.
