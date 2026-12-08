---
pr: 7415
title: "fix(agents): render queued prompt previews as markdown"
date: 2026-10-29
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): render queued prompt previews as markdown

[#7415](https://github.com/macro-inc/macro/pull/7415), merged 2026-10-29.

## Symptom

Collapsed queued agent prompts could show serialized markup for links and mentions.

## Root cause

`QueuedRow` displayed the prompt as plain text after stripping agent context.

## Fix

`QueuedPrompts.tsx` renders the collapsed content with inert, single-line `StaticMarkdown`. The expanded editor uses the composer's Markdown features.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx` adds preview rendering coverage.

## Prior art

- [#6955](https://github.com/macro-inc/macro/pull/6955): introduced the collapsed queued prompt previews.
