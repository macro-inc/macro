---
pr: 2610
title: "fix(call): correctly filter calls in attachments and support click on attachment to go to call record"
date: 2026-04-16
area: "call"
crates: []
paths:
  - "js/app/CLAUDE.md"
  - "js/app/packages/channel/Attachments/ChannelAttachmentEntitySection.tsx"
  - "js/app/packages/channel/Attachments/attachment-utils.ts"
severity: user-facing
source: enriched
---

# fix(call): correctly filter calls in attachments and support click on attachment to go to call record

[#2610](https://github.com/macro-inc/macro/pull/2610), merged 2026-04-16.

## Symptom

Channel attachment results could include calls from other channels.

## Root cause

`buildAttachmentEntityFilters` in `attachment-utils.ts` built filters from the attachments alone and did not constrain calls by channel.

## Fix

`ChannelAttachmentEntitySection.tsx` passes the current channel ID to the builder. The filter uses `call_filters.channel_ids` to scope calls to that channel.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
