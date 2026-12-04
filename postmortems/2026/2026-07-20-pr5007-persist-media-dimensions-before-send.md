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
source: backfilled
---

# fix(channel): persist media dimensions before send

[#5007](https://github.com/macro-inc/macro/pull/5007), merged 2026-07-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Resolves image and video dimensions alongside upload while keeping the attachment pending until both complete. The final sendable attachment now consistently includes its dimensions.\n\nRoot cause: staged uploads marked media sendable before background dimension extraction finished, allowing messages to persist null dimensions—especially for slower video metadata. Adds deferred-dimension regression coverage for both images and videos.\n\nValidation: upload attachment tests passed 6/6, frontend typecheck, and Biome.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/tests/upload-attachments.test.ts`

## Prior art

_not recorded_
