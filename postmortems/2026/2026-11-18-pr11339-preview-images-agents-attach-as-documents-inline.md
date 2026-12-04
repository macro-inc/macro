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
source: enriched
---

# fix(channel): preview images agents attach as documents inline

[#11339](https://github.com/macro-inc/macro/pull/11339), merged 2026-11-18.

## Symptom

Images attached by agents appeared only as file chips in channel messages.

## Root cause

The attachments view gave inline media treatment to static image and video attachments, while uploaded agent images arrived as documents.

## Fix

The channel attachment view recognizes image documents and renders them using the shared media preview components. The media viewer and actions use the document's blob loader.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Message/Attachments.test.tsx` and `tests/document-image-attachments.test.tsx` cover image document previews.

## Prior art

None found.
