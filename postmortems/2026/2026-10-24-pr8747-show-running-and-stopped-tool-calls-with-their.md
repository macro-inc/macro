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
source: backfilled
---

# fix(agents): show running and stopped tool calls with their own label

[#8747](https://github.com/macro-inc/macro/pull/8747), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

#8741 gave failed Macro tool calls in agent sessions their renderer's label and icon. A call still running, or one its turn cut off, still rendered the summary card with the tool's code name ("AddSharedCalendarEvent", shimmering while it ran, or with "Stopped"), so the same call changed name as it finished.

## Fix

Same rule as #8741: when the call's arguments fit the tool, `MacroToolCall` renders it through the registered renderer; otherwise it keeps the summary row.

```
running  ─► RenderTool(isComplete=false, no response)  → own label + icon, text shimmers
stopped  ─► RenderTool(stopped, no response)           → own label + icon, "Stopped"
failed   ─► RenderTool(error=reason, no response)      → (unchanged from #8741)
done     ─► RenderTool(response)                       → (unchanged)
args don't parse (still arriving, malformed) ─► summary row with the tool's name
```

- **Running.** The render context carries a per-call `running` flag (`!isComplete` while the message streams), and `BaseTool` passes it to `Tool.Row`, which applies the agent UI's existing `magic-chip-shimmer` to the row text, the same sweep the summary row's title used. Renderers that already show their own in-progress state (image generation's spinner, Starting agent session…) keep it.
- **Stopped.** `ToolErrorContext` now carries a `{ kind: 'failed', reason? } | { kind: 'stopped' }` ending. `BaseTool` shows **Stopped** on the right, not faded (as the summary row did), and **Failed** as before. Renderers that wait for a result stop waiting either way; image generation says "Image generation stopped" rather than "failed". When the harness later reports the call's real outcome (the in-memory agent's web fetch keeps running server-side after Stop and then fails), the row follows the log and shows that outcome instead.
- **Arguments replaced mid-run.** `RenderTool` parses its arguments once at mount. It used to mount only finished calls; a running call's arguments can still be replaced (a harness may send `{}` before the real input), so `MacroToolCall` remounts the renderer when the argument content changes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.test.tsx`
- `apps/web/src/features/block-agent/component/parts/MacroToolCall.test.tsx`
- `apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/AgentSessionActions.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/BookingLinks.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/CalendarTools.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/CodingAgents.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/GenerateImage.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/Spreadsheet.test.tsx`

## Prior art

_not recorded_
