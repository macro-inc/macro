---
pr: 11337
title: "fix(mobile): draw the top edge fade on every touch platform"
date: 2026-11-19
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx"
  - "apps/web/src/components/app/mobile/MobileEdgeFade.tsx"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/browser-test/touch-sidebar.browser.e2e.ts"
severity: user-facing
source: enriched
---

# fix(mobile): draw the top edge fade on every touch platform

[#11337](https://github.com/macro-inc/macro/pull/11337), merged 2026-11-19.

## Symptom

On Android and mobile web, channel messages stayed visible beneath the floating header instead of fading under it.

## Root cause

`MobileTopEdgeFade` checked `isPlatform('ios')`, even though its touch layouts now float the header on other platforms.

## Fix

`MobileEdgeFade.tsx` drops the iOS gate. It draws the top fade outside iOS when the mobile content inset provides its height.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx` covers the non-iOS fade and `apps/web/src/components/view-shell/ViewShell.test.tsx` updates layout coverage.

## Prior art

None found.
