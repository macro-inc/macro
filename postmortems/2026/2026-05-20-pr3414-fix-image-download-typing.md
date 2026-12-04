---
pr: 3414
title: "fix(downloads): fix image download typing"
date: 2026-05-20
area: "downloads"
crates: []
paths:
  - "js/app/packages/core/util/imageActions.ts"
severity: user-facing
source: backfilled
---

# fix(downloads): fix image download typing

[#3414](https://github.com/macro-inc/macro/pull/3414), merged 2026-05-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Currently, we download all image files from chat as .pngs. This is incorrect for non-PNGs. So now we look at the filetype header and download with the appropriate extension.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
