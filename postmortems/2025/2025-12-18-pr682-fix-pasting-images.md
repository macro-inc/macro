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
source: enriched
---

# fix(channels/ai): fix pasting images

[#682](https://github.com/macro-inc/macro/pull/682), merged 2025-12-18.

## Symptom

Pasting an image silently skipped the image.

## Root cause

`extractFileSystemEntries` skipped file items whose `webkitGetAsEntry()` returned null, including pasted images.

## Fix

`itemToEntry` in `dataTransfer.ts` falls back to `getAsFile()`. It wraps the result as a synthetic file entry for the upload flow.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
