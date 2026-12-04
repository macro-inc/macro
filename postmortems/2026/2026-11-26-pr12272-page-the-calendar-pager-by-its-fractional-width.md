---
pr: 12272
title: "fix(desktop): page the calendar pager by its fractional width"
date: 2026-11-26
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/SnapPager/SnapPager.test.ts"
  - "apps/web/src/components/ui/components/SnapPager/SnapPager.tsx"
  - "apps/web/src/features/calendar-view/calendar-view.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.test.tsx"
severity: user-facing
source: backfilled
---

# fix(desktop): page the calendar pager by its fractional width

[#12272](https://github.com/macro-inc/macro/pull/12272), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-39: Calendar week view opens scrolled between last week and this week (SnapPager sub-pixel drift)

## Fix

SnapPager's CSS places page N at N times the viewport's fractional width, but the controller wrote and read `scrollLeft` with the rounded `clientWidth`, so the rounding error times the 1,000-page track offset left the week view up to 500px off. Offsets now use the layout width (`getBoundingClientRect().width`); existing pager tests mock it alongside `clientWidth`.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-39-snappager/evidence/after-native.log` (run dir `.../evidence/after-run`): at 1440, 1441 and 1300px, on open, after Today and after Next/Previous, the active page sits at the pager edge (-0.12px), Sun 22-Sat 28 is visible and the selected date is today (Thu 26).
- **Checks:** `just check`, `bun run check` in apps/web (types and Biome), `bunx vitest run src/components/ui/components/SnapPager src/features/calendar src/features/calendar-view` (762 passed with TZ=UTC; two time-of-day tests in features/calendar fail in a non-UTC local timezone with or without this change), and a new `SnapPager.test.ts` for the fractional-width math.

## Prior art

_not recorded_
