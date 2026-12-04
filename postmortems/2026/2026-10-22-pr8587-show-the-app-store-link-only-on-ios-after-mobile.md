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
source: backfilled
---

# fix(marketing): show the App Store link only on iOS after mobile signup

[#8587](https://github.com/macro-inc/macro/pull/8587), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Meta ad traffic lands in a mobile browser and goes through the mobile email
capture. The confirmation page (`/mobile-signup-sent`) offered every visitor a
"Download our mobile app" link to the App Store. Android visitors were sent to
an App Store page they can't use, and there is no production Android app.

## Fix

- `utilMobileSignup.ts`: add `isIOS`, which matches iPhone/iPod/iPad and
  touch-capable "Macintosh" (iPadOS Safari), with unit tests.
- `RouteMobileSignupSent.tsx`: render the App Store pill only when `isIOS` is
  true. Detection runs on mount, so the prerendered HTML omits the link.
  Android and everyone else see only the check-your-email,
  finish-on-desktop message. Conversion tracking is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/marketing/src/app/utils/utilMobileSignup.test.ts`

## Prior art

_not recorded_
