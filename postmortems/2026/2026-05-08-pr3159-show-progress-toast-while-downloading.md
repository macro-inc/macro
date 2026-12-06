---
pr: 3159
title: "fix(video): show progress toast while downloading"
date: 2026-05-08
area: "video"
crates: []
paths:
  - "js/app/packages/block-video/component/TopBar.tsx"
  - "js/app/packages/block-video/signal/blockData.ts"
  - "js/app/packages/service-clients/service-storage/util/fetchPresigned.ts"
severity: user-facing
source: enriched
---

# fix(video): show progress toast while downloading

[#3159](https://github.com/macro-inc/macro/pull/3159), merged 2026-05-08.

## Symptom

Downloading a large video appeared frozen while the browser waited for the file.

## Root cause

The download handler in `block-video/component/TopBar.tsx` awaited `getBlob` without supplying a progress callback.

## Fix

`TopBar.tsx` starts a persistent progress toast before fetching the file, and passes `onProgress` to the streamed download. The toast is dismissed when the download finishes or fails.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
