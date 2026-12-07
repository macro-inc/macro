---
pr: 1461
title: "fix(channel): retsore (accidentally) deleted channel image attachments [bbb896f]"
date: 2026-02-11
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/Attachment.tsx"
severity: user-facing
source: enriched
---

# fix(channel): retsore (accidentally) deleted channel image attachments [bbb896f]

[#1461](https://github.com/macro-inc/macro/pull/1461), merged 2026-02-11.

## Symptom

Static image attachments were missing from the channel attachment preview.

## Root cause

`Attachment.tsx` lacked a branch for static media attachment blocks.

## Fix

Handle static images and videos in `Attachment.tsx` with `ImagePreview` and `VideoPreview`. The branch displays pending state and offers removal when the caller supplies a callback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
