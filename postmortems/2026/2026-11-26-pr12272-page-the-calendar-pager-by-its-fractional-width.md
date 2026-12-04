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
source: enriched
---

# fix(desktop): page the calendar pager by its fractional width

[#12272](https://github.com/macro-inc/macro/pull/12272), merged 2026-11-26.

## Symptom

The desktop calendar could open between pages, with the active week offset hundreds of pixels.

## Root cause

CSS used fractional page widths, while `createSnapPager` used rounded `clientWidth` for offsets deep in the track.

## Fix

`SnapPager.tsx` measures `getBoundingClientRect().width` for page positions. The arithmetic now agrees with layout.

## How it was found

A native desktop run measured the active week 485.6 pixels away from the pager edge.

## Prevention

`SnapPager.test.ts` adds a fractional-width case, and the calendar view and pager-context tests mock the layout width.

## Prior art

None found.
