---
pr: 2803
title: "fix: internal image dragging"
date: 2026-04-23
area: "repo"
crates: []
paths:
  - "js/app/packages/channel/Media/MediaImage.tsx"
  - "js/app/packages/core/component/ImageGalleryPreview.tsx"
  - "js/app/packages/core/component/ImagePreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "js/app/packages/core/component/ProfilePicture.tsx"
  - "js/app/packages/core/directive/fileFolderDrop.ts"
  - "js/app/packages/core/directive/internalDragState.ts"
severity: user-facing
source: backfilled
---

# fix: internal image dragging

[#2803](https://github.com/macro-inc/macro/pull/2803), merged 2026-04-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

There is now a 50px threshold for dragging internal images before `fileFolderDrop` will recognize them as droppable. Add `use:internalDrag` to add this to any other element.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
