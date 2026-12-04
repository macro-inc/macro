---
pr: 682
title: "fix(channels/ai): fix pasting images"
date: 2025-12-18
area: "channels/ai"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/packages/core/util/dataTransfer.ts"
  - "js/app/packages/core/util/tests/data-transfer.test.ts"
  - "js/app/vitest.config.ts"
severity: user-facing
source: backfilled
---

# fix(channels/ai): fix pasting images

[#682](https://github.com/macro-inc/macro/pull/682), merged 2025-12-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

commit f4887d46 (folder upload) introduced extractFileSystemEntries which uses webkitGetAsEntry() to get file system entries. This works for drag-and-drop but returns null for clipboard-pasted images, which were silently skipped.

Added fallback to getAsFile() when webkitGetAsEntry() returns null, wrapping the result in a synthetic FileSystemFileEntry.

https://github.com/user-attachments/assets/3b5ecc7b-7985-4f5d-8cb3-11f60c652532

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/util/tests/data-transfer.test.ts`

## Prior art

_not recorded_
