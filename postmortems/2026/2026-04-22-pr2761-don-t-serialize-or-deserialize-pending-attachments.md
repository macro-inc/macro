---
pr: 2761
title: "fix(channels): don't serialize or deserialize pending attachments"
date: 2026-04-22
area: "channels"
crates: []
paths:
  - "js/app/packages/channel/Input/attachment-tracker.ts"
severity: user-facing
source: enriched
---

# fix(channels): don't serialize or deserialize pending attachments

[#2761](https://github.com/macro-inc/macro/pull/2761), merged 2026-04-22.

## Symptom

Reloading persisted channel input could restore an attachment whose upload was still pending when it was saved.

## Root cause

`createInputAttachmentTracker` persisted the raw attachment list without filtering on `pending`.

## Fix

Add a serializer and deserializer in `attachment-tracker.ts` that both filter out pending attachments. This also drops pending entries from older snapshots.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
