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
source: backfilled
---

# fix(calendar): hide the phone hour label the current time overlaps

[#13095](https://github.com/macro-inc/macro/pull/13095), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On phones, the calendar's fixed hour gutter drew the current time over the nearest hour label for a few minutes on either side of each hour, so "10:08" and "10am" printed on top of each other in Day, 3-day and Week. The gutter now hides an hour label while the current time's label overlaps it, and shows it again once the time moves clear.

The overlap check lives in the gutter's measuring primitive (`createMobileGridAxis`), which already holds both boxes; the view only applies it. A new phone-only fixture in the calendar-view browser suite (`axis.html`) renders the real gutter beside a Day, 3-day and Week grid laid out like the calendar page, at fixed clocks from 9:55 to 10:30, and checks that no visible hour label touches the time; it fails without the change, both before and after the hour. Desktop has no time text in the hour axis, only the hover pill on the now line, so it is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/browser-test/axis.browser.e2e.ts`
- `apps/web/src/features/calendar-view/browser-test/axis.html`
- `apps/web/src/features/calendar-view/browser-test/axis.tsx`

## Prior art

_not recorded_
