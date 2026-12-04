---
pr: 8994
title: "fix(agents): hide internal context in prompt bubbles"
date: 2026-10-29
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): hide internal context in prompt bubbles

[#8994](https://github.com/macro-inc/macro/pull/8994), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Internal agent context can appear in queued prompt previews, and prompt bubbles
pass the context envelope into Markdown rendering.

MACRO-01a1792e-e147-735b-b7aa-b8497e1568a4

## Fix

- Strip the private context prefix before rendering user prompt parts, covering
  both the optimistic echo and stored messages after reload.
- Hide the prefix in queued previews and editors, retaining it when saving edits.
- Reuse `stripAgentContext` so only a valid leading internal envelope is hidden;
  quoted, embedded, or malformed user text keeps its existing behavior.
- Keep transport and fold data intact, along with prompt-origin attribution.
- Add regression coverage and context-bearing examples to the agent UI gallery;
  document the behavior in the app agent guide.

The gallery examples exercise the real prompt and queued-message components with
synthetic context-bearing prompts. The queued preview previously showed the raw
prefix; it now shows just the request. The expanded editor and prompt bubbles
also retain only user text after reload, including on a phone viewport.

| Before | After |
| --- | --- |
|  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/component/AgentMessage.test.tsx`
- `apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx`

## Prior art

_not recorded_
