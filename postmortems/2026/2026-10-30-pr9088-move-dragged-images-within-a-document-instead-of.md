---
pr: 9088
title: "fix(markdown): move dragged images within a document instead of copying"
date: 2026-10-30
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/draggable-block/draggableBlockPlugin.ts"
severity: user-facing
source: enriched
---

# fix(markdown): move dragged images within a document instead of copying

[#9088](https://github.com/macro-inc/macro/pull/9088), merged 2026-10-30.

## Symptom

Dragging an image within a Markdown document inserted a duplicate and left the original in place.

## Root cause

The drag from `MarkdownImage.tsx` did not identify the source node to the block-move plugin, so the file-drop handler treated it as new content.

## Fix

The image drag includes its node key and `draggableBlockPlugin.ts` uses that key for moves started in the same editor. A drop into another editor still follows its normal copy path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
