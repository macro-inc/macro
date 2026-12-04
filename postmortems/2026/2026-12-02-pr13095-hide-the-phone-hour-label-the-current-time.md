---
pr: 13095
title: "fix(calendar): hide the phone hour label the current time overlaps"
date: 2026-12-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/justfile"
  - "apps/web/src/features/calendar-view/browser-test/axis.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/axis.html"
  - "apps/web/src/features/calendar-view/browser-test/axis.tsx"
  - "apps/web/src/features/calendar-view/primitives/create-mobile-grid-axis.ts"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-grid-axis.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): hide the phone hour label the current time overlaps

[#13095](https://github.com/macro-inc/macro/pull/13095), merged 2026-12-02.

## Symptom

The current-time label overlapped the nearest hour label in phone Day, 3-day, and Week calendar views.

## Root cause

The mobile hour axis measured both labels but rendered them independently even when their boxes overlapped.

## Fix

`create-mobile-grid-axis.ts` exposes an overlap check. `calendar-grid-axis.tsx` hides the overlapping hour label until the current-time label moves clear.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/browser-test/axis.browser.e2e.ts` checks the real phone gutter around an hour boundary in three views.

## Prior art

None found.
