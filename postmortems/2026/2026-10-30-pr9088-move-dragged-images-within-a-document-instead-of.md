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
source: backfilled
---

# fix(markdown): move dragged images within a document instead of copying

[#9088](https://github.com/macro-inc/macro/pull/9088), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Dragging an image to a new spot in a markdown document left the original
in place and inserted a second copy. The image's drag never reached the
block-move plugin, so the drop fell through to the editor's file-drop
handler, which reads a dragged `` as new content: it fetched the
image from its URL, uploaded it as a new file and inserted that.

Task: MACRO-4264

## Fix

```
before: drag  ─▶ drop ─▶ fileFolderDrop ─▶ fetch src, upload, insert   (copy)
after:  drag  ─▶ dragstart tags node key ─▶ draggableBlockPlugin
                         same editor?  yes ─▶ move node, show drop line     (move)
                                       no  ─▶ fileFolderDrop                (copy, as before)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
