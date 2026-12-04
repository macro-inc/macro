---
pr: 10702
title: "fix(agents): keep a tool run folded across blank lines between calls"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/activity-turn.ts"
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/state/tool-groups.test.ts"
  - "apps/web/src/features/block-agent/state/tool-groups.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): keep a tool run folded across blank lines between calls

[#10702](https://github.com/macro-inc/macro/pull/10702), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Models often emit a bare newline as a text part between tool calls (common in code-mode turns). The transcript's grouping treated it as prose, so one run of calls split into several adjacent "Used N tools" rows, and any thought next to the blank line was left as a loose row between them. The session fold already ignores whitespace-only text when it builds segments; the transcript's `segmentParts` did not.

## Fix

- Whitespace-only text joins a tool run and renders nothing inside it. It never forms a group by itself, so thought-only runs still stay visible.
- The activity browser replay now emits blank lines between calls. Without the fix it settles to 4 runs instead of 2.
- A program whose saved record hasn't loaded (every reopen) or can't be read counts the fold's receipt rows, so a run of programs and thoughts folds immediately instead of rendering as loose thoughts until the records arrive.
- Unit tests for `segmentParts` and `Message`, and a line in the AI chat agent guide.

Macro agent session: https://macro.com/app/agent/83462655-dc53-5f2c-bb2b-9d094c292956

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/browser-test/activity-turn.ts`
- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`
- `apps/web/src/features/block-agent/state/tool-groups.test.ts`

## Prior art

_not recorded_
