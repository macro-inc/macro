---
pr: 11339
title: "fix(channel): preview images agents attach as documents inline"
date: 2026-11-18
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Media/MediaGrid.tsx"
  - "apps/web/src/features/channel/Media/MediaImage.tsx"
  - "apps/web/src/features/channel/Media/MediaImageActions.tsx"
  - "apps/web/src/features/channel/Media/MediaViewerDialog.tsx"
  - "apps/web/src/features/channel/Media/media-items.ts"
  - "apps/web/src/features/channel/Message/Attachments.test.tsx"
  - "apps/web/src/features/channel/Message/Attachments.tsx"
  - "apps/web/src/features/channel/Message/DocumentImagePreview.tsx"
  - "apps/web/src/features/channel/Message/MediaPreview.tsx"
  - "apps/web/src/features/channel/Message/tests/document-image-attachments.test.tsx"
  - "apps/web/src/lib/queries/storage/binary-document.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channel): preview images agents attach as documents inline

[#11339](https://github.com/macro-inc/macro/pull/11339), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Images that agents post (charts, screenshots) showed only as file chips,
while images people upload preview inline. Agents store a file they made with
`macro.documents.upload()` and send it with `channel.send(text, { documents })`,
so the attachment is a `document`. The composer uploads people's images to
static file storage and attaches them as `static/image`. Message attachments
only rendered `static/image` and `static/video` inline, so an image document
always fell through to the chip row.

## Fix

```
attachment ─┬─ static/image | static/video ──────────────────────────────► MediaPreview
            └─ document ─► item preview: fileType is an image? ── yes ──► MediaPreview (presigned URL)
                                                              └─ always ─► file chip
```

An image-typed document goes through the same `MediaPreview` grid and
lightbox that uploads use, loaded from the document's existing presigned URL
(`useBinaryDocumentQuery`, the image viewer's source). Messages already sent
pick this up too, as do images attached from Drive. Its chip stays below, so
open, rename and share still work.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/Attachments.test.tsx`
- `apps/web/src/features/channel/Message/tests/document-image-attachments.test.tsx`

## Prior art

_not recorded_
