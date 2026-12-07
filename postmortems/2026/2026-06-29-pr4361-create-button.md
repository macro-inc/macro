---
pr: 4361
title: "fix(mobile): create button"
date: 2026-06-29
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDock.tsx"
  - "js/app/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
severity: user-facing
source: enriched
---

# fix(mobile): create button

[#4361](https://github.com/macro-inc/macro/pull/4361), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Change mobile dock menu items in `MobileDock.tsx` to use `onPointerDown` for selection. Remove the one-shot document click suppression and its invocation when opening the menu.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
