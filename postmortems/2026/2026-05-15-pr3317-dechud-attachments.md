---
pr: 3317
title: "fix(ui): dechud attachments"
date: 2026-05-15
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/channel/Attachments/AttachmentEntityList.tsx"
  - "js/app/packages/channel/Attachments/AttachmentEntityRow.tsx"
  - "js/app/packages/channel/Attachments/MediaGallery.tsx"
  - "js/app/packages/channel/Attachments/SectionHeader.tsx"
  - "js/app/packages/channel/Media/MediaGrid.tsx"
severity: user-facing
source: enriched
---

# fix(ui): dechud attachments

[#3317](https://github.com/macro-inc/macro/pull/3317), merged 2026-05-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use a single-column attachment list and let names shrink for truncation in `AttachmentEntityList.tsx` and `AttachmentEntityRow.tsx`. Update media gallery and section spacing, center the grid, and restyle the Load More control.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
