---
pr: 3018
title: "fix(ui): mobile settings tab && qr code"
date: 2026-05-01
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/lessons/launch.tsx"
  - "js/app/packages/app/component/settings/MobileApp.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/macro-icons/app-store.svg"
severity: user-facing
source: enriched
---

# fix(ui): mobile settings tab && qr code

[#3018](https://github.com/macro-inc/macro/pull/3018), merged 2026-05-01.

## Symptom

The Mobile App settings tab compressed its contents.

## Root cause

_not recorded_

## Fix

`settings/MobileApp.tsx` changes the tab to a scrollable flex layout. The app-download QR code and link treatment are also updated in the onboarding launch lesson.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2790](https://github.com/macro-inc/macro/pull/2790): Addressed the layout of the same settings surface on mobile.
