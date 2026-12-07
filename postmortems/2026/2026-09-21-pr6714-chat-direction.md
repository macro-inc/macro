---
pr: 6714
title: "fix(agents): chat direction"
date: 2026-09-21
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.test.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): chat direction

[#6714](https://github.com/macro-inc/macro/pull/6714), merged 2026-09-21.

## Symptom

Short agent transcripts sat at the bottom above the composer. The attachment control also moved away from the editor when the composer expanded.

## Root cause

The shared `ThreadList` always added a bottom-alignment offset to short lists. `ChatComposer.tsx` rendered the attachment button with the remaining controls.

## Fix

Add a `shortListAlign` option and use start alignment with 16 pixels of top padding in `Transcript.tsx`. Place the attachment button beside the editor in both composer layouts.

## How it was found

_not recorded_

## Prevention

`block-agent/component/Transcript.test.tsx` asserts top alignment with mobile insets and the new header padding.

## Prior art

None found.
