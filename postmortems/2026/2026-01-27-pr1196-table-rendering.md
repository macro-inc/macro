---
pr: 1196
title: "fix(ai): table rendering"
date: 2026-01-27
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/debug/Component.tsx"
  - "js/app/packages/core/component/AI/component/debug/mockData.ts"
  - "js/app/packages/core/component/AI/component/message/ChatMessageMarkdown.tsx"
  - "js/app/packages/core/component/AI/util/stream/index.ts"
  - "js/app/packages/core/component/AI/util/stream/pausableStream.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
severity: user-facing
source: enriched
---

# fix(ai): table rendering

[#1196](https://github.com/macro-inc/macro/pull/1196), merged 2026-01-27.

## Symptom

Markdown tables in AI replies were hidden while the reply streamed.

## Root cause

`StaticMarkdown.tsx` applied a hidden class in its table renderer whenever `isGenerating()` returned true.

## Fix

Remove the generation flag from `ChatMessageMarkdown.tsx` and the static renderer so tables can render as tokens arrive. Add a table fixture and a pausable stream to the AI debug view for inspecting partial output.

## How it was found

_not recorded_

## Prevention

`AI/component/debug/Component.tsx` adds a manual `TableStream` check with pause, slow playback, raw output, and reset.

## Prior art

None found.
