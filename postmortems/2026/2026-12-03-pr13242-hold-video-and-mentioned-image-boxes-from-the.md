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
source: backfilled
---

# fix(channel): hold video and mentioned image boxes from the first frame

[#13242](https://github.com/macro-inc/macro/pull/13242), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The channel list measures a message's row when it mounts. #12571 locked unsized message images to a fixed box, but two media surfaces still changed height afterwards and shifted the conversation:

- A message video grew from `min-h-20` to its real shape when its metadata arrived: 152px to 271px in a wide pane, 152px to 202px in a narrow one.
- An image document mentioned in a message appeared only once its preview resolved, so the message grew from 0px. `ImageDocumentCard` then swapped its 256px status area for an image sized by its bytes, and collapsed to 47px while it had a URL but no bytes yet.

## Fix

- **Videos** (`MediaGrid.tsx`): a message video takes its box from the first frame.
  - With a stored size, it uses that shape scaled to fit 480px. Without one, it uses 480×270 (16:9).
  - The box is never smaller than 160×80, so a very wide or tall clip still has room for its controls.
  - The preview, the inline player and the open button fill the box with `object-contain`, so neither metadata nor Play inline resizes it.
- **Mentioned image card** (`ImageDocumentCard.tsx`): the card is 448px wide, capped at its container. Its preview frame is always 256px tall.
  - The status and the image sit inside that frame. The image fits without being enlarged.
  - The same card renders historical AI image results (`LegacyGeneratedImage`), so they get the same frame.
- **Held card** (`MentionedImages.tsx`):
  - A mention that names an image file type in its `blockName` (as agents' mentions do) shows a placeholder from the first frame. The placeholder is the same size as the card, fetches nothing and opens nothing.
  - The real card replaces it once the preview confirms a readable image, and the preview can still remove it.
  - A mention that doesn't say what it points at waits for the preview, as before.
  - `DocumentMentionRef` now carries the mention's `documentName`, which names the placeholder.
  - The preview lookup is keyed by the document id alone, so re-parsing the message keeps the subscription.
  - **Decision:** if the same document is mentioned twice, first as a generic file and then as an image, the first mention wins and the card waits for the preview. Conflicting hints mean one is stale, and waiting is the previous behavior.
- **Browser test** (`media-boxes.browser.e2e.ts`): a backend-free fixture holds back each file, preview and signed URL, then releases them one at a time.
  - It covers unsized images and a gallery, an unsized video, a 4:3 video with a stored size, a 12:1 thin video, and a mentioned image.
  - It asserts that each section's height and the size of every media box stay the same at each step, and after inline playback starts.
  - It runs at 1300px and 390px in the `desktop`, `phone` and new `phone-webkit` (iPhone 13 WebKit) projects.
  - The file handler answers video byte-range requests with a full 200 response. WebKit loads metadata and plays from it.
- **Guides**: `docs/agent-guide/channels.md`, `docs/agent-guide/ai-chat.md` and `apps/web/AGENTS.md` describe the boxes and the test.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/MentionedImages.test.tsx`
- `apps/web/src/features/channel/browser-test/clip-480x360.webm`
- `apps/web/src/features/channel/browser-test/clip-640x360.webm`
- `apps/web/src/features/channel/browser-test/document-images.browser.e2e.ts`
- `apps/web/src/features/channel/browser-test/document-images/preview-adapter.ts`
- `apps/web/src/features/channel/browser-test/fixture-files.ts`
- `apps/web/src/features/channel/browser-test/media-boxes.browser.e2e.ts`
- `apps/web/src/features/channel/browser-test/media-boxes.html`
- `apps/web/src/features/channel/browser-test/media-boxes.tsx`
- `apps/web/src/features/channel/browser-test/playwright.config.ts`
- `apps/web/src/lib/core/util/documentMentions.test.ts`

## Prior art

_not recorded_
