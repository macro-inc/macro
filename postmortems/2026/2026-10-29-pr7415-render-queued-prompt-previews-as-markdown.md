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
source: backfilled
---

# fix(agents): render queued prompt previews as markdown

[#7415](https://github.com/macro-inc/macro/pull/7415), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

A queued agent prompt's collapsed row printed its markdown as plain text, so a prompt with a link or a mention showed serialized markup such as `<m-link>{"url":…}</m-link>`. Hiding `<m-agent-context>` with `stripAgentContext` fixed one case, but the rest of the markup still showed up.

## Fix

- `QueuedPrompts.tsx`: the collapsed preview renders through the single-line `StaticMarkdown` surface (`singleLineMarkdownTheme`), like the collapsed channel input. Agent context is still stripped. The preview is `inert`, so clicking a chip or link expands the row instead of following it, and screen readers still get the text. "Attached files" and "Compact the conversation" stay plain labels.
- The expanded row editor is built with the composer's features (`withMentions`, `withEmojis`, `withLinks`, `withCode`, app link resolver), so a queued prompt edits the way it was written.
- Tests cover the preview surface, the fallback labels, and the live draft. The agent guide describes the rendered preview.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx`

## Prior art

_not recorded_
