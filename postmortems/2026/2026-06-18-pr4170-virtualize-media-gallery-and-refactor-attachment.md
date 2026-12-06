---
pr: 4170
title: "fix(channels): virtualize media gallery and refactor attachment entity resolution"
date: 2026-06-18
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Attachments/ChannelAttachmentEntitySection.tsx"
  - "js/app/packages/channel/Attachments/MediaGallery.tsx"
  - "js/app/packages/channel/Attachments/SectionHeader.tsx"
  - "js/app/packages/channel/Attachments/attachment-utils.ts"
  - "js/app/packages/channel/Media/MediaGrid.tsx"
  - "js/app/packages/channel/Media/MediaImage.tsx"
  - "js/app/packages/channel/Media/media-items.ts"
  - "js/app/packages/queries/channel/channel-attachments.ts"
  - "js/app/packages/queries/channel/tests/channel-attachments.test.ts"
severity: user-facing
source: enriched
---

# fix(channels): virtualize media gallery and refactor attachment entity resolution

[#4170](https://github.com/macro-inc/macro/pull/4170), merged 2026-06-18.

## Symptom

Large channel media galleries loaded too many tiles at once. Document attachment lookup could also reach unrelated entity types.

## Root cause

`MediaGallery` rendered a non-virtualized grid, and the attachment Soup query did not restrict unreferenced entity types.

## Fix

Use a row-based virtual gallery with width-dependent columns and prefetch near the end. `ChannelAttachmentEntitySection.tsx` compiles a query from attached entity IDs and excludes entity types absent from the list.

## How it was found

_not recorded_

## Prevention

Updated the attachment query test in `queries/channel/tests/channel-attachments.test.ts` for the changed paging defaults.

## Prior art

None found.
