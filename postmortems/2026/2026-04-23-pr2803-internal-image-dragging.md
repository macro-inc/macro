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
source: enriched
---

# fix: internal image dragging

[#2803](https://github.com/macro-inc/macro/pull/2803), merged 2026-04-23.

## Symptom

Images dragged within the app could not be intentionally dropped through the file and folder drop handler.

## Root cause

`fileFolderDrop.ts` rejected every drag with the internal marker, regardless of how far the image had moved.

## Fix

`internalDragState.ts` adds the `internalDrag` directive and tracks whether the pointer has moved 50 px. Image components use the directive, and `fileFolderDrop.ts` accepts a marked drag after it exceeds that threshold.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2062](https://github.com/macro-inc/macro/pull/2062): Introduced internal drag tagging and rejection to prevent duplicate images.
