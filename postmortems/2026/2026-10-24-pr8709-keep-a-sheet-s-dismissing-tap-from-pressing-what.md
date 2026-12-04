---
pr: 8709
title: "fix(mobile): keep a sheet's dismissing tap from pressing what it covered"
date: 2026-10-24
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/components/app/mobile/browser-test/index.html"
  - "apps/web/src/components/app/mobile/browser-test/playwright.config.ts"
  - "apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/browser-test/vite.config.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(mobile): keep a sheet's dismissing tap from pressing what it covered

[#8709](https://github.com/macro-inc/macro/pull/8709), merged 2026-10-24.

## Symptom

Tapping a phone sheet's backdrop could dismiss the sheet and activate a control underneath, such as Remove inbox or Back.

## Root cause

Corvu dismissed on a pointer event, and synchronously unmounting the sheet removed its scrim before the browser dispatched the rest of the tap.

## Fix

`MobileDrawer.tsx` captures and cancels the trusted compatibility mouse events and click after a dismissing outside pointer. The capture is temporary and is skipped if the outside pointer is prevented.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/mobile/browser-test/stacked-sheets.browser.e2e.ts` exercises stacked Settings and event dialogs.

## Prior art

- [#8670](https://github.com/macro-inc/macro/pull/8670): Placed the scrim above a stacked phone sheet, affecting where the leaked tap landed.
