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
source: backfilled
---

# fix(video): show progress toast while downloading

[#3159](https://github.com/macro-inc/macro/pull/3159), merged 2026-05-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Streams the presigned-URL response and reports progress to a persistent toast, so clicking Download on a large video gives immediate feedback and a live percentage instead of appearing frozen until the file lands.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
