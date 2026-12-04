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
source: backfilled
---

# fix(calls): drop LiveKit's unused screen-share service on Android

[#9392](https://github.com/macro-inc/macro/pull/9392), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Google Play's foreground service declaration asks us to justify every
foreground service type in the uploaded bundle. `livekit-android` 2.29.0
merges in its `ScreenCaptureService` with type `mediaProjection`, plus the
`FOREGROUND_SERVICE_MEDIA_PROJECTION` permission. Android calls never share a
screen: the native call plugin has no screen share, and the web Screen share
control uses livekit-client inside the WebView. So the app declares a type it
cannot use or demonstrate.

## Fix

- The app manifest removes LiveKit's `ScreenCaptureService` and the
  `FOREGROUND_SERVICE_MEDIA_PROJECTION` permission with `tools:node="remove"`.
  The merged manifest's only foreground service is now `CallService`
  (`phoneCall|microphone|camera`). `USE_FULL_SCREEN_INTENT` is unchanged.
- `docs/development/android.md` states the call service's foreground service
  types and the removal.
- Bumps the Android versionCode to 22 so this ships as a Play release. The
  native floor stays where it is, because older installs don't need the change.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
