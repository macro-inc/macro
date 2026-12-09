---
pr: 8427
title: "fix(mobile): reserve alpha branding for desktop"
date: 2026-10-21
area: "mobile"
crates:
  - "marketing"
  - "web"
paths:
  - "apps/marketing/src/app/routes/RouteMobileSignupSent.tsx"
  - "apps/web/src/features/settings/MobileApp.test.tsx"
  - "apps/web/src/features/settings/MobileApp.tsx"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/gen/android/app/src/main/res/drawable/ic_macro_alpha_foreground.xml"
  - "apps/web/tauri/src-tauri/gen/android/app/src/main/res/drawable/ic_macro_foreground.xml"
  - "apps/web/tauri/src-tauri/gen/android/app/src/main/res/mipmap-anydpi-v26/ic_launcher.xml"
  - "apps/web/tauri/src-tauri/gen/android/app/src/main/res/mipmap-anydpi/ic_launcher.xml"
  - "apps/web/tauri/src-tauri/gen/android/app/src/main/res/values/strings.xml"
  - "apps/web/tauri/src-tauri/icons/mobile-alpha.svg"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(mobile): reserve alpha branding for desktop

[#8427](https://github.com/macro-inc/macro/pull/8427), merged 2026-10-21.

## Symptom

Mobile settings, signup downloads, and Android launcher assets still showed Alpha branding.

## Root cause

The mobile labels and Android product metadata and artwork retained the desktop designation.

## Fix

`MobileApp.tsx` and `RouteMobileSignupSent.tsx` remove the designation from mobile copy. The Android configuration restores the app name and bumps the version code alongside unbadged launcher art.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/MobileApp.test.tsx` updates coverage for the mobile download screen.

## Prior art

None found.
