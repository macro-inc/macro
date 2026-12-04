---
pr: 5007
title: "fix(channel): persist media dimensions before send"
date: 2026-07-20
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/tests/upload-attachments.test.ts"
  - "apps/web/src/features/channel/Input/upload-attachments.ts"
severity: user-facing
source: enriched
---

# fix(channel): persist media dimensions before send

[#5007](https://github.com/macro-inc/macro/pull/5007), merged 2026-07-20.

## Symptom

Sent channel messages could persist missing dimensions for image or video attachments,
especially when video metadata arrived slowly.

## Root cause

`uploadInputAttachments` marked uploaded media ready before the background dimension
lookup completed.

## Fix

`apps/web/src/features/channel/Input/upload-attachments.ts` starts dimension extraction
alongside the upload and awaits both before publishing the sendable attachment. It sets
width and height on the attachment before replacing the pending entry.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Input/tests/upload-attachments.test.ts` defers image and
video dimension resolution and checks that each attachment remains pending until
dimensions are available.

## Prior art

None found.
