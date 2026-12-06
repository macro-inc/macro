---
pr: 9392
title: "fix(calls): drop LiveKit's unused screen-share service on Android"
date: 2026-11-03
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/tauri/src-tauri/gen/android/app/src/main/AndroidManifest.xml"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "docs/development/android.md"
severity: user-facing
source: enriched
---

# fix(calls): drop LiveKit's unused screen-share service on Android

[#9392](https://github.com/macro-inc/macro/pull/9392), merged 2026-11-03.

## Symptom

The Android release bundle declared a screen-capture foreground service that could not
be demonstrated in the app for Play review.

## Root cause

The dependency manifest from LiveKit added a `mediaProjection` service and permission
even though the native call plugin does not share screens.

## Fix

`apps/web/tauri/src-tauri/gen/android/app/src/main/AndroidManifest.xml` removes the
unused service and permission from the merged manifest. `tauri.android.conf.json`
increments the Android version code for the release.

## How it was found

The Play foreground service declaration surfaced the unused media projection type.

## Prevention

No new regression test added.

## Prior art

None found.
