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
source: backfilled
---

# fix(agents): show a failed tool call with its own label, icon and reason

[#8741](https://github.com/macro-inc/macro/pull/8741), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

In an agent session, a failed Macro tool call rendered as the tool's code name with a generic wrench and "Failed" (for example `AddSharedCalendarEvent  Failed`), while the same call's success row reads "Add to calendar" with its calendar icon. It happened for every tool, Update and Delete calendar event included, and the reason the tool gave was never shown. Found on dev on October 24 while verifying #8703.

## Fix

`MacroToolCall` used the registered renderer only for successful calls and dropped every failure to a summary `ToolCard` with the raw name. A failed call now goes through the same renderer, with no result and with the failure (and the tool's reason, when it gave one) in `ToolErrorContext`:

```
failed call ──► RenderTool(error = reason, no response)
                   └─ ToolErrorContext { reason }
                        └─ renderer's BaseTool: own label + icon, faded,
                           "Failed ›" opens the reason
```

The reason is the error text the tool returned to the agent, or the `message` of a result that reports `success: false` (and the error code of a failed web fetch or search), which `MacroToolCall` already used to decide the call failed. It sits behind the caret on Failed, the same disclosure a successful row uses for its result, so rows stay one line in the tool window on desktop and phone.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/parts/MacroToolCall.test.tsx`
- `apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/AgentSessionActions.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/BookingLinks.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/CalendarTools.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/CodingAgents.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/GenerateImage.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/SendConfirmedEmail.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/Spreadsheet.test.tsx`

## Prior art

_not recorded_
