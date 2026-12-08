---
pr: 11263
title: "fix(channels): list every attachment its message shows in the Attachments tab"
date: 2026-11-18
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pr/component/PullRequestAttachment.tsx"
  - "apps/web/src/features/channel/Attachments/AttachmentChipRow.tsx"
  - "apps/web/src/features/channel/Attachments/AttachmentEntityList.tsx"
  - "apps/web/src/features/channel/Attachments/ChannelAttachmentEntitySection.test.tsx"
  - "apps/web/src/features/channel/Attachments/ChannelAttachmentEntitySection.tsx"
  - "apps/web/src/features/channel/Message/AttachmentChip.tsx"
  - "apps/web/src/features/channel/Message/Attachments.tsx"
severity: user-facing
source: enriched
---

# fix(channels): list every attachment its message shows in the Attachments tab

[#11263](https://github.com/macro-inc/macro/pull/11263), merged 2026-11-18.

## Symptom

A channel's Attachments tab could omit deleted, inaccessible, or pull request
attachments that were still shown in messages.

## Root cause

The Documents list in `ChannelAttachmentEntitySection` rendered only entities returned
by Soup, which does not return every referenced attachment.

## Fix

`apps/web/src/features/channel/Attachments/ChannelAttachmentEntitySection.tsx` keeps the
loading state until Soup returns, then renders unmatched attachments as chip rows.
`Message/AttachmentChip.tsx` shares the message's chip with the attachment list.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Attachments/ChannelAttachmentEntitySection.test.tsx`
covers attachment hydration and fallback chips.

## Prior art

- [#8818](https://github.com/macro-inc/macro/pull/8818): Also fixes the display of shared pull request attachments.
