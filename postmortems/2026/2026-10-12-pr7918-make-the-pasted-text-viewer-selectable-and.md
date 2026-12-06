---
pr: 7918
title: "fix(paste): make the pasted text viewer selectable and copyable"
date: 2026-10-12
area: "paste"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/paste/PasteTextViewer.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(paste): make the pasted text viewer selectable and copyable

[#7918](https://github.com/macro-inc/macro/pull/7918), merged 2026-10-12.

## Symptom

Users could not select or copy text in the pasted-text or referenced-text viewer.

## Root cause

The portaled viewer inherited the global selection ban. `AgentInput` and `ChatComposer` also prevented pointer events delegated from the viewer as though they were editor padding taps.

## Fix

`PasteTextViewer.tsx` opts into text selection. Both composers ignore delegated events whose targets are outside the actual composer element.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/components/ChatComposer.test.tsx` and `apps/web/src/features/block-agent/ui/AgentInput.test.tsx` cover portaled viewer events.

## Prior art

None found.
