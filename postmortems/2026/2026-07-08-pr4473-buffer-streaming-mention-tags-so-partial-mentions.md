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
source: enriched
---

# fix(chat): buffer streaming mention tags so partial mentions never render as raw text

[#4473](https://github.com/macro-inc/macro/pull/4473), merged 2026-07-08.

## Symptom

An incomplete document mention tag could appear as raw text while a chat response streamed.

## Root cause

The stream forwarded partial mention markup before the Markdown renderer had a complete tag.

## Fix

`bufferedStream.ts` supports a plugin that holds a mention until it closes. The plugin uses the renderer's parsed tail context to skip code blocks and flushes held text on stream end, inactivity, or the size cap.

## How it was found

_not recorded_

## Prevention

`js/app/packages/core/component/AI/util/stream/bufferedStream.test.ts` and `mentionPlugin.test.ts` cover stream buffering. `js/app/packages/core/component/LexicalMarkdown/tailContext.test.ts` covers parsed tail context.

## Prior art

None found.
