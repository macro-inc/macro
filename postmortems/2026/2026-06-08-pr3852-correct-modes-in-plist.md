---
pr: 3852
title: "fix(ios): correct modes in plist"
date: 2026-06-08
area: "ios"
crates: []
paths:
  - "js/app/tauri/src-tauri/Info.ios.plist"
  - "js/app/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
  - "js/app/tauri/src-tauri/gen/apple/project.yml"
severity: user-facing
source: enriched
---

# fix(ios): correct modes in plist

[#3852](https://github.com/macro-inc/macro/pull/3852), merged 2026-06-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Remove `picture-in-picture` from the iOS background modes in `js/app/tauri/src-tauri/Info.ios.plist`. The app no longer declares that mode.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
