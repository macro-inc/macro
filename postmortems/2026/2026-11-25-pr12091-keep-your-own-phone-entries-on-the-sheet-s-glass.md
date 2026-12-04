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
source: backfilled
---

# fix(time-tracking): keep your own phone entries on the sheet's glass

[#12091](https://github.com/macro-inc/macro/pull/12091), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In a task's phone Time sheet the viewer's own entries sat on a lighter band than a teammate's, because their swipe rows paint an opaque panel to hide the edit and delete icons at rest, while other people's rows show the sheet's translucent glass. On this sheet the swipe row is now transparent at rest with its icons hidden, and fills with the sheet's opaque menu colour only while it is swiped (as `SwipeToReplyRow` styles off the row's `data-swipe-*` state), so the swipe looks and works as before; `SwipableRow` and its other users are unchanged. A new backend-free Playwright suite mounts the real sheet in light and dark and checks the rows at rest, the fill while a row is dragged, edit on a full right swipe, and the return to rest after a short release and a delete swipe.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/time-tracking/browser-test/fixture.tsx`
- `apps/web/src/features/time-tracking/browser-test/index.html`
- `apps/web/src/features/time-tracking/browser-test/playwright.config.ts`
- `apps/web/src/features/time-tracking/browser-test/sheet.browser.e2e.ts`
- `apps/web/src/features/time-tracking/browser-test/task-time-adapter.ts`
- `apps/web/src/features/time-tracking/browser-test/vite.config.ts`

## Prior art

_not recorded_
