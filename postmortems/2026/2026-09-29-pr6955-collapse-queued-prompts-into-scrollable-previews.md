---
pr: 6955
title: "fix(agents): collapse queued prompts into scrollable previews"
date: 2026-09-29
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-changes/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): collapse queued prompts into scrollable previews

[#6955](https://github.com/macro-inc/macro/pull/6955), merged 2026-09-29.

## Symptom

Long queued agent prompts occupied full editor rows, and extra prompts were behind a separate control.

## Root cause

`QueuedPrompts.tsx` rendered each displayed message as a live editor instead of opening an editor on demand.

## Fix

The queue uses single-line previews in a bounded scroll area. Opening a row reveals its own scrollable editor and collapses the previous one. Escape collapses the editor and returns focus to the preview.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx` adds expansion and keyboard coverage. The debug gallery includes long and editable queued prompts.

## Prior art

None found.
