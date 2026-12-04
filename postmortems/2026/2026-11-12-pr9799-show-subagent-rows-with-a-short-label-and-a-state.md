---
pr: 9799
title: "fix(agents): show subagent rows with a short label and a state, not the raw brief"
date: 2026-11-12
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/subagent.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/subagent.html"
  - "apps/web/src/features/block-agent/browser-test/subagent.tsx"
  - "apps/web/src/features/block-agent/component/parts/SubagentToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/ui/TextShimmer.tsx"
  - "apps/web/src/features/block-agent/ui/ToolCard.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Subagent.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Subagent.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): show subagent rows with a short label and a state, not the raw brief

[#9799](https://github.com/macro-inc/macro/pull/9799), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Subagent rows showed the raw delegation brief as their label, cut off mid-word by the row controls. Agent-session rows also had a squeezed "subagent" tag and showed no state once finished. Main removed Macro's own `Subagent` tool (#10429), so this PR no longer adds a `description` to it. It only fixes how existing subagent rows render.

## Fix

- Agent-session rows: the fallback "subagent" tag is gone. The row is titled by the call's description (Claude Code and similar harnesses send one), else the first line of the brief, and says Running, Done or Failed. Expanding shows labeled Instructions (height-capped) and Result.
- Chat rows (saved `Subagent` calls): titled by the first line of the brief, with a tooltip, and say Running, Done or Failed. The instructions and result sit behind the disclosure, which keeps an accessible name when the call failed.
- Long tool-row titles end in an ellipsis instead of being clipped, and never cover the state. The text inside the tooltip's flex trigger and the shimmer's grid never got an ellipsis before.
- A backend-free browser check (desktop and phone) covers both renderers. The agent guide is updated.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/browser-test/subagent.browser.e2e.ts`
- `apps/web/src/features/block-agent/browser-test/subagent.html`
- `apps/web/src/features/block-agent/browser-test/subagent.tsx`
- `apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx`
- `apps/web/src/lib/core/component/AI/component/tool/Subagent.test.tsx`

## Prior art

_not recorded_
