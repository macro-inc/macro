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
source: backfilled
---

# fix(web): stop mention pills flashing during AI response streaming

[#6533](https://github.com/macro-inc/macro/pull/6533), merged 2026-09-17.

## Symptom

Mention pills in AI responses repeatedly flashed between a loading placeholder and their resolved title as tokens streamed in. The static markdown renderer rebuilds its tree on each update, which restarted each mention's viewport-gated lazy decorator—even when its preview data was already cached.

## Root cause

_not recorded_

## Fix

Render mention decorators eagerly in both AI chat and agent-session text. Resolved mentions can use cached preview data immediately on each reparse, without waiting for another intersection callback. This stays enabled after generation finishes so completion does not introduce one last placeholder flash; uncached mentions still load normally.

The streaming debug page now uses the production `ChatMessageMarkdown` component, and the app agent guide includes a regression check for mention stability during streaming and completion.

## How it was found

_not recorded_

## Prevention

- `just check` and `git diff --check` passed.
- 28 existing tests passed: mention buffering (14), buffered streaming (8), and assistant message rendering (6). The rendering suite required `NODE_OPTIONS=--no-experimental-webstorage` to avoid a Node storage API incompatibility.
- Exercised a real mention with no stored title in the local streaming debug page and confirmed its resolved title rendered. Automated flicker instrumentation timed out, so continuous visual verification remains incomplete.

## Prior art

_not recorded_
