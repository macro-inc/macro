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
source: enriched
---

# fix(channel): hold image documents' tiles while they load

[#12571](https://github.com/macro-inc/macro/pull/12571), merged 2026-12-02.

## Symptom

Messages containing agent-attached images grew as thumbnails loaded, moving the channel underneath the reader.

## Root cause

Document attachments carried no image dimensions and rendered as separate previews that expanded from a spinner.

## Fix

Collect image documents into one `DocumentImageGallery` with fixed square tiles. Keep each tile's space reserved through loading and update the shared media grid.

## How it was found

A local channel fixture measured substantial message growth for document images while static images stayed at their final height.

## Prevention

`apps/web/src/features/channel/Message/Attachments.test.tsx` and the channel `document-images.browser.e2e.ts` cover grouping and stable height.

## Prior art

- [#11339](https://github.com/macro-inc/macro/pull/11339): It introduced inline rendering for image documents.
