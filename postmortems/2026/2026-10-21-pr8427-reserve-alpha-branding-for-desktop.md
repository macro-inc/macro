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
source: backfilled
---

# fix(mobile): reserve alpha branding for desktop

[#8427](https://github.com/macro-inc/macro/pull/8427), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Alpha branding is intended for the desktop app, but Android and the mobile download screens still carry it. This follows up on #8100 and #8351.

## Fix

- Remove Alpha from the mobile settings and signup download copy.
- Restore Android's app name to Macro and remove the badge from both adaptive and legacy launcher icons.
- Remove the unused mobile Alpha artwork and update the settings guide and native icon documentation.
- Preserve the desktop Alpha icons, download page, and settings labels.
- Bump Android's version code from 7 to 8 for the launcher changes. Use the documented `skip-android-update` and `skip-ios-update` labels: this cosmetic change does not change the native/web contract, so it can ship with the next native release.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/MobileApp.test.tsx`

## Prior art

_not recorded_
