---
pr: 6575
title: "fix(agents): settle every turn but the live one in the agent transcript"
date: 2026-09-17
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.test.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ToolCallPart.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/state/live-turn.test.ts"
  - "apps/web/src/features/block-agent/state/live-turn.ts"
  - "apps/web/src/features/block-agent/ui/index.ts"
  - "apps/web/src/features/block-agent/ui/types.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): settle every turn but the live one in the agent transcript

[#6575](https://github.com/macro-inc/macro/pull/6575), merged 2026-09-17.

## Symptom

Past turns in agent transcripts could continue to show Thinking, Calling Tools, and working animations.

## Root cause

`AgentMessage.tsx` treated any agent message with `stop == null` as live, including superseded turns the fold had closed without a stop reason.

## Fix

`Transcript.tsx` and `live-turn.ts` use the session's working state to pick at most one live turn. `AgentMessage.tsx` uses that verdict for working rows, and `ToolCallPart.tsx` settles leftover active tool calls outside the live turn.

## How it was found

Persisted fold recordings contained multiple agent turns with no stop reason.

## Prevention

`apps/web/src/features/block-agent/state/live-turn.test.ts` tests live turn selection. `AgentMessage.test.tsx`, `Transcript.test.tsx`, and `parts/ToolCallPart.test.tsx` exercise the working and settled displays.

## Prior art

None found.
