---
pr: 13242
title: "fix(channel): hold video and mentioned image boxes from the first frame"
date: 2026-12-03
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Media/MediaGrid.tsx"
  - "apps/web/src/features/channel/Message/MentionedImages.test.tsx"
  - "apps/web/src/features/channel/Message/MentionedImages.tsx"
  - "apps/web/src/features/channel/browser-test/clip-480x360.webm"
  - "apps/web/src/features/channel/browser-test/clip-640x360.webm"
  - "apps/web/src/features/channel/browser-test/document-images.browser.e2e.ts"
  - "apps/web/src/features/channel/browser-test/document-images/preview-adapter.ts"
  - "apps/web/src/features/channel/browser-test/fixture-files.ts"
  - "apps/web/src/features/channel/browser-test/media-boxes.browser.e2e.ts"
  - "apps/web/src/features/channel/browser-test/media-boxes.html"
  - "apps/web/src/features/channel/browser-test/media-boxes.tsx"
  - "apps/web/src/features/channel/browser-test/playwright.config.ts"
  - "apps/web/src/lib/core/component/ImageDocumentCard.tsx"
  - "apps/web/src/lib/core/util/documentMentions.test.ts"
  - "apps/web/src/lib/core/util/documentMentions.ts"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channel): hold video and mentioned image boxes from the first frame

[#13242](https://github.com/macro-inc/macro/pull/13242), merged 2026-12-03.

## Symptom

Videos and mentioned images changed channel message row height after loading, shifting the conversation.

## Root cause

`MediaGrid` initially used a minimum video height and let metadata change it. Mentioned image cards did not reserve a stable box through preview and image loading.

## Fix

Reserve video dimensions from stored size or a fixed fallback in `MediaGrid.tsx`. Allocate and keep the image card box through metadata and byte loading in `MentionedImages.tsx` and `ImageDocumentCard.tsx`.

## How it was found

_not recorded_

## Prevention

`media-boxes.browser.e2e.ts` covers stable size on desktop and phone. `MentionedImages.test.tsx` covers mentioned image rendering.

## Prior art

- [#12571](https://github.com/macro-inc/macro/pull/12571): reserved stable boxes for unsized message images.
