---
pr: 7272
title: "fix(android): keep login banner above system navigation"
date: 2026-09-30
area: "android"
crates:
  - "web"
paths:
  - "apps/web/src/features/auth/banner/Banner.tsx"
  - "docs/AGENT_GUIDE/login.md"
severity: user-facing
source: backfilled
---

# fix(android): keep login banner above system navigation

[#7272](https://github.com/macro-inc/macro/pull/7272), merged 2026-09-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Keep the signed-out Login / Sign Up banner above the native bottom safe area so Android’s system navigation bar no longer covers its buttons. Add the device verification step to the login guide.

Android inset reporting is provided by #7237; this PR contains only the banner fix and guide update.

Validation: `just check` passed after the history cleanup. Verified Login with a physical tap on a Samsung using the dev build with #7237 applied; the Android dev APK build also passed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
