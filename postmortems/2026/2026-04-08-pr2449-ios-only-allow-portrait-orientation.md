---
pr: 2449
title: "fix[ios]: only allow portrait orientation"
date: 2026-04-08
area: "unknown"
crates: []
paths:
  - "js/app/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
severity: user-facing
source: enriched
---

# fix[ios]: only allow portrait orientation

[#2449](https://github.com/macro-inc/macro/pull/2449), merged 2026-04-08.

## Symptom

The iOS app supported landscape rotation.

## Root cause

`Info.plist` listed both landscape orientations under the supported interface orientations.

## Fix

`app_iOS/Info.plist` removes the landscape-left and landscape-right declarations. The remaining orientation entries govern rotation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
