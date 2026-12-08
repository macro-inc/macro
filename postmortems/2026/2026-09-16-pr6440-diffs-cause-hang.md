---
pr: 6440
title: "fix: diffs cause hang"
date: 2026-09-16
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/EditToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/ElicitationPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/MacroToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/OutputToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/PathsToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/SearchToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/SubagentToolCall.tsx"
  - "apps/web/src/features/block-agent/component/parts/TerminalToolCall.tsx"
  - "apps/web/src/features/block-agent/ui/PierreDiff.test.tsx"
  - "apps/web/src/features/block-agent/ui/PierreDiff.tsx"
  - "apps/web/src/features/block-agent/ui/ToolCard.test.tsx"
  - "apps/web/src/features/block-agent/ui/ToolCard.tsx"
  - "apps/web/src/features/block-agent/ui/diff-workers.test.ts"
  - "apps/web/src/features/block-agent/ui/diff-workers.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix: diffs cause hang

[#6440](https://github.com/macro-inc/macro/pull/6440), merged 2026-09-16.

## Symptom

An agent transcript with diffs could hang while rendering.

## Root cause

The collapsible tool UI read its children to test whether a body existed, which instantiated expensive diff components even while closed.

## Fix

Tool call components pass `hasContent` explicitly so closed bodies can stay unmounted. `PierreDiff.tsx` uses shared lazy workers for highlighting and limits the size of rendered diffs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
