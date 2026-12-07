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
source: enriched
---

# fix(agents): hide internal context in prompt bubbles

[#8994](https://github.com/macro-inc/macro/pull/8994), merged 2026-10-29.

## Symptom

Agent prompt bubbles and queued prompt previews could display an internal context prefix.

## Root cause

The rendering paths passed the raw prompt into Markdown and the queue editor without stripping its context envelope.

## Fix

In `AgentMessage.tsx` and `QueuedPrompts.tsx`, display paths reuse `stripAgentContext`. Queue edits preserve the valid envelope on save and strip it from the editor value.

## How it was found

_not recorded_

## Prevention

`AgentMessage.test.tsx` and `QueuedPrompts.test.tsx` cover hiding the prefix and preserving it on edit.

## Prior art

None found.
