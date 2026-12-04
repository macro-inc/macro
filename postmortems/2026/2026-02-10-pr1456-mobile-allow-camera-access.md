---
pr: 1456
title: "fix[mobile]: allow camera access"
date: 2026-02-10
area: "unknown"
crates: []
paths:
  - "js/app/tauri/src-tauri/Info.ios.plist"
  - "js/app/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
severity: user-facing
source: enriched
---

# fix[mobile]: allow camera access

[#1456](https://github.com/macro-inc/macro/pull/1456), merged 2026-02-10.

## Symptom

_not recorded_

## Root cause

The iOS attachment capture configuration lacked camera, microphone, and photo library usage descriptions.

## Fix

Add the three usage descriptions to `js/app/tauri/src-tauri/Info.ios.plist`. They cover photo and video capture, audio recording, and choosing attachments from the library.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
