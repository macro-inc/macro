---
pr: 2062
title: "fix: image dragging bug"
date: 2026-03-19
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/ImageGalleryPreview.tsx"
  - "js/app/packages/core/component/ImagePreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "js/app/packages/core/directive/fileFolderDrop.ts"
severity: user-facing
source: enriched
---

# fix: image dragging bug

[#2062](https://github.com/macro-inc/macro/pull/2062), merged 2026-03-19.

## Symptom

Dragging an image already displayed in the app could duplicate it through the file drop handler.

## Root cause

`fileFolderDrop.ts` could handle internal image drags as external file drops because the drag sources did not mark their origin.

## Fix

`ImageGalleryPreview.tsx`, `ImagePreview.tsx`, and `MarkdownImage.tsx` add an internal MIME marker on drag start. `fileFolderDrop.ts` skips drag and drop handling when that marker is present.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
