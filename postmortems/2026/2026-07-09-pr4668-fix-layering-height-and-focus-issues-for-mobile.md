---
pr: 4668
title: "fix(email/mobile): fix layering, height and focus issues for mobile email drawer"
date: 2026-07-09
area: "email/mobile"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDrawer.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/component/FromInboxSelector.tsx"
  - "js/app/packages/block-email/component/MobileEmailComposeDrawer.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(email/mobile): fix layering, height and focus issues for mobile email drawer

[#4668](https://github.com/macro-inc/macro/pull/4668), merged 2026-07-09.

## Symptom

The mobile email composer had layering, height, and focus problems.

## Root cause

The general drawer used a fixed maximum height, while the compose drawer calculated its own snap height. Some compose overlays used the default portal scope.

## Fix

`MobileDrawer.tsx` accepts viewport-relative maximum and target heights and accounts for the keyboard. `MobileEmailComposeDrawer.tsx` uses the shared drawer and focus scrolling, and `BaseInput.tsx` and `FromInboxSelector.tsx` support local compose overlays.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
