---
pr: 12091
title: "fix(time-tracking): keep your own phone entries on the sheet's glass"
date: 2026-11-25
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/time-tracking/browser-test/fixture.tsx"
  - "apps/web/src/features/time-tracking/browser-test/index.html"
  - "apps/web/src/features/time-tracking/browser-test/playwright.config.ts"
  - "apps/web/src/features/time-tracking/browser-test/sheet.browser.e2e.ts"
  - "apps/web/src/features/time-tracking/browser-test/task-time-adapter.ts"
  - "apps/web/src/features/time-tracking/browser-test/vite.config.ts"
  - "apps/web/src/features/time-tracking/views/mobile/task-time-sheet.tsx"
severity: user-facing
source: enriched
---

# fix(time-tracking): keep your own phone entries on the sheet's glass

[#12091](https://github.com/macro-inc/macro/pull/12091), merged 2026-11-25.

## Symptom

In the mobile task Time sheet, the viewer's own time entries appeared on a different background from other entries.

## Root cause

The swipe row painted an opaque panel at rest to conceal its actions, while non-swipeable rows used the translucent sheet.

## Fix

In `task-time-sheet.tsx`, keep the swipe row transparent at rest and hide its actions. Apply an opaque fill while the row is actively swiped.

## How it was found

_not recorded_

## Prevention

`sheet.browser.e2e.ts` covers rest and swipe appearance in light and dark, full-swipe editing, and returning to rest.

## Prior art

None found.
