---
pr: 9158
title: "fix(mobile): snap a drawer back open when its owner refuses a drag close"
date: 2026-10-30
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts"
severity: user-facing
source: enriched
---

# fix(mobile): snap a drawer back open when its owner refuses a drag close

[#9158](https://github.com/macro-inc/macro/pull/9158), merged 2026-10-30.

## Symptom

Dragging down the Android incoming-share drawer could leave a blurred backdrop blocking the app while the sheet sat offscreen.

## Root cause

Corvu moved the drawer to its closed snap point before its owner refused the close to ask for discard confirmation.

## Fix

Control the active snap point in `MobileDrawer.tsx). Restore the open point when a close request leaves the drawer open.

## How it was found

Android offline and update qualification reproduced the blocked state.

## Prevention

`mobile/browser-test/stacked-sheets.browser.e2e.ts` covers dragging down the share sheet and completing discard.

## Prior art

- [#8839](https://github.com/macro-inc/macro/pull/8839): Changed the same drawer to honor a refused close when handling taps.
