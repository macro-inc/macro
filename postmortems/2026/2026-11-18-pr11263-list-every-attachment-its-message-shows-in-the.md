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
source: backfilled
---

# fix(channels): list every attachment its message shows in the Attachments tab

[#11263](https://github.com/macro-inc/macro/pull/11263), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A channel's Attachments tab hydrated its Documents list through Soup, which returns only live entities the viewer can list, so an attachment to a trashed or deleted document, one the viewer cannot open, or a pull request vanished from the tab, and a channel holding only those said "No documents in this channel yet." while its messages showed them. The list now keeps its loading state until Soup answers, then shows Soup's entities as rows and every attachment still missing from the answer as the same chip its message shows (moved into a shared `AttachmentChip`, truncating inside the row on phones).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Attachments/ChannelAttachmentEntitySection.test.tsx`

## Prior art

_not recorded_
