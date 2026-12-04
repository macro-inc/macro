---
pr: 4473
title: "fix(chat): buffer streaming mention tags so partial mentions never render as raw text"
date: 2026-07-08
area: "chat"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
  - "js/app/packages/core/component/AI/component/debug/StaticMarkdownStream.tsx"
  - "js/app/packages/core/component/AI/component/message/AssistantMessageParts.test.tsx"
  - "js/app/packages/core/component/AI/component/message/AssistantMessageParts.tsx"
  - "js/app/packages/core/component/AI/component/message/ChatMessageMarkdown.tsx"
  - "js/app/packages/core/component/AI/state/createChatController.ts"
  - "js/app/packages/core/component/AI/util/stream/bufferedStream.test.ts"
  - "js/app/packages/core/component/AI/util/stream/bufferedStream.ts"
  - "js/app/packages/core/component/AI/util/stream/index.ts"
  - "js/app/packages/core/component/AI/util/stream/mentionPlugin.test.ts"
  - "js/app/packages/core/component/AI/util/stream/mentionPlugin.ts"
  - "js/app/packages/core/component/AI/util/stream/types.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/tailContext.test.ts"
  - "js/app/packages/core/component/LexicalMarkdown/tailContext.ts"
severity: user-facing
source: backfilled
---

# fix(chat): buffer streaming mention tags so partial mentions never render as raw text

[#4473](https://github.com/macro-inc/macro/pull/4473), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adds a plugin system to bufferedStream.ts and a mention-buffering plugin that holds back in-progress <m-document-mention> tags — releasing them atomically on close, skipping tags landing in code blocks by reading the tail editor state the renderer already parsed (a ref on the chat controller, no reparsing), and flushing raw on stream end, quiet stall, or size cap so nothing is held forever (macro-2153).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/component/AI/component/message/AssistantMessageParts.test.tsx`
- `js/app/packages/core/component/AI/util/stream/bufferedStream.test.ts`
- `js/app/packages/core/component/AI/util/stream/mentionPlugin.test.ts`
- `js/app/packages/core/component/LexicalMarkdown/tailContext.test.ts`

## Prior art

_not recorded_
