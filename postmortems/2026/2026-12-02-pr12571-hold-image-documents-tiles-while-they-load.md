---
pr: 12571
title: "fix(channel): hold image documents' tiles while they load"
date: 2026-12-02
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Media/MediaGrid.tsx"
  - "apps/web/src/features/channel/Message/Attachments.test.tsx"
  - "apps/web/src/features/channel/Message/Attachments.tsx"
  - "apps/web/src/features/channel/Message/DocumentImageGallery.tsx"
  - "apps/web/src/features/channel/Message/DocumentImagePreview.tsx"
  - "apps/web/src/features/channel/Message/MediaPreview.tsx"
  - "apps/web/src/features/channel/Message/tests/document-image-attachments.test.tsx"
  - "apps/web/src/features/channel/browser-test/document-images.browser.e2e.ts"
  - "apps/web/src/features/channel/browser-test/document-images.html"
  - "apps/web/src/features/channel/browser-test/document-images.tsx"
  - "apps/web/src/features/channel/browser-test/document-images/binary-document-adapter.ts"
  - "apps/web/src/features/channel/browser-test/document-images/chip-adapter.tsx"
  - "apps/web/src/features/channel/browser-test/document-images/preview-adapter.ts"
  - "apps/web/src/features/channel/browser-test/vite.config.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channel): hold image documents' tiles while they load

[#12571](https://github.com/macro-inc/macro/pull/12571), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Agents and bots attach the image files they make as `document` attachments
(the SDK has no way to upload a static image), and since #11339 the channel
shows those inline. Each one rendered as its own single-image preview: a
400px tile, stacked one under the next, starting as a 60px spinner because a
document carries no width or height. Every image that loaded grew the message
by up to about 340px, so the channel moved under the reader. On a local
stack, a message with nine such images grew from 722px to 3394px over the
second after it was drawn; the same eight PNGs uploaded from the composer
(static images with their sizes) drew at their final 482px and never moved.

## Fix

```
before                         after
[spinner 60]  -> [400x400]     [200][200][200][200]   placeholders until the
[spinner 60]  -> [400x400]     [200][200][200][200]   URL arrives, then the
...one row per image           [200]                  image, same box
```

All of a message's image documents go into one gallery, as uploaded images
do. A message image without a size takes a square box of the size it can grow
to (400px alone, 200px in a gallery), with the image contained in it, from
the moment it is known to be an image; while its signed URL is on its way a
placeholder with the same frame holds its place.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/Attachments.test.tsx`
- `apps/web/src/features/channel/Message/tests/document-image-attachments.test.tsx`
- `apps/web/src/features/channel/browser-test/document-images.browser.e2e.ts`
- `apps/web/src/features/channel/browser-test/document-images.html`
- `apps/web/src/features/channel/browser-test/document-images.tsx`
- `apps/web/src/features/channel/browser-test/document-images/binary-document-adapter.ts`
- `apps/web/src/features/channel/browser-test/document-images/chip-adapter.tsx`
- `apps/web/src/features/channel/browser-test/document-images/preview-adapter.ts`
- `apps/web/src/features/channel/browser-test/vite.config.ts`

## Prior art

_not recorded_
