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
source: backfilled
---

# fix(channels): virtualize media gallery and refactor attachment entity resolution

[#4170](https://github.com/macro-inc/macro/pull/4170), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR improves performance and UX for channels with large numbers of attachments by virtualizing the media gallery grid and refactoring how document attachments are resolved and displayed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/queries/channel/tests/channel-attachments.test.ts`

## Prior art

_not recorded_
