---
pr: 1446
title: "fix(md): fix image copy caused by unchecked nulls"
date: 2026-02-10
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
  - "js/app/packages/lexical-core/nodes/MediaNode.ts"
  - "js/app/packages/lexical-core/transformers/image.ts"
severity: user-facing
source: enriched
---

# fix(md): fix image copy caused by unchecked nulls

[#1446](https://github.com/macro-inc/macro/pull/1446), merged 2026-02-10.

## Symptom

Copying an image in the Markdown editor could fail when its size constraints contained null values.

## Root cause

`MediaNode.ts` and the constrained-image transformer in `transformers/image.ts` treated only `undefined` as a missing dimension.

## Fix

`MediaNode` now omits null dimensions, and `I_IMAGE_CONSTRAINED` treats either nullish value as absent and normalizes null on import. The Markdown image and video decorators also allow dragging and tint the loading overlay.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
