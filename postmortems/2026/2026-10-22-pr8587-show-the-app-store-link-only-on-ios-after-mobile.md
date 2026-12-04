---
pr: 8587
title: "fix(marketing): show the App Store link only on iOS after mobile signup"
date: 2026-10-22
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/app/routes/RouteMobileSignupSent.tsx"
  - "apps/marketing/src/app/utils/utilMobileSignup.test.ts"
  - "apps/marketing/src/app/utils/utilMobileSignup.ts"
severity: user-facing
source: enriched
---

# fix(marketing): show the App Store link only on iOS after mobile signup

[#8587](https://github.com/macro-inc/macro/pull/8587), merged 2026-10-22.

## Symptom

Android users were shown an App Store link after submitting the mobile signup form.

## Root cause

`RouteMobileSignupSent.tsx` rendered the download link regardless of platform.

## Fix

`utilMobileSignup.ts` adds `isIOS`, including touch-capable iPadOS browsers identifying as Macintosh. The confirmation route checks it on mount and only shows the link on iOS.

## How it was found

_not recorded_

## Prevention

`apps/marketing/src/app/utils/utilMobileSignup.test.ts` covers iPhone, iPadOS, Android, and desktop detection.

## Prior art

None found.
