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
source: backfilled
---

# fix: diffs cause hang

[#6440](https://github.com/macro-inc/macro/pull/6440), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/ui/PierreDiff.test.tsx`
- `apps/web/src/features/block-agent/ui/ToolCard.test.tsx`
- `apps/web/src/features/block-agent/ui/diff-workers.test.ts`

## Prior art

_not recorded_
