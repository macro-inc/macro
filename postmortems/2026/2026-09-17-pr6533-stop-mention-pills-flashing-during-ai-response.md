---
pr: 6533
title: "fix(web): stop mention pills flashing during AI response streaming"
date: 2026-09-17
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/TextPart.tsx"
  - "apps/web/src/lib/core/component/AI/component/debug/StaticMarkdownStream.tsx"
  - "apps/web/src/lib/core/component/AI/component/message/ChatMessageMarkdown.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(web): stop mention pills flashing during AI response streaming

[#6533](https://github.com/macro-inc/macro/pull/6533), merged 2026-09-17.

## Symptom

Mention pills in streaming AI responses flashed between their resolved labels and loading placeholders.

## Root cause

Static Markdown reparsed on each stream update, restarting viewport-gated mention decorators even when the preview data was cached.

## Fix

`ChatMessageMarkdown.tsx` and agent `TextPart.tsx` render mention decorators eagerly through streaming and completion. The streaming debug page uses the production chat Markdown component.

## How it was found

A streaming run with a real mention reproduced the flash.

## Prevention

`docs/AGENT_GUIDE/ai-chat.md` adds a manual regression check for steady mention labels and icons through streaming and completion.

## Prior art

None found.
