---
pr: 13110
title: "fix(calendar): keep the current time inside the grid when today is the first day"
date: 2026-12-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/browser-test/grid.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/grid.tsx"
  - "apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/tool-preview.tsx"
  - "apps/web/src/features/calendar/calendar.css"
severity: user-facing
source: backfilled
---

# fix(calendar): keep the current time inside the grid when today is the first day

[#13110](https://github.com/macro-inc/macro/pull/13110), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When today was the first column of a time grid's week, pointing at the current time cut the time off at the grid's left edge. On the calendar page this happened every week on its first day (Sundays by default), with the navigation open or closed. The agent's event preview hit it too: a multi-day draft starting today, or a repeating draft's week on a Sunday. The expanded pill opens to the left of today's column, into the hour gutter, and FullCalendar sizes that gutter from the hour labels, narrower than the pill. A first-column today now opens the time inside its column, the same `left: 0` the Day view already used. That rule now covers the Day view too, since its only column is the first. As in the Day view, the small resting marker on those days also sits at the column's start instead of in the gutter. On any other day the pill still opens to the left of the line, and on phones, where the pill is hidden, nothing changes.

The `width: 4.5rem` rule on the week's axis cells, which looks meant to make room for the pill, never took effect: FullCalendar's inline column width wins, so every axis cell measured 40px with it. It is removed rather than fixed, because widening the gutter to fit the pill would take about 30px from every week's day columns for a hover state.

Tests: the grid fixture can draw the grid as the calendar page does (`?surface=page`, `CalendarGrid` outside an embed). A new case there hovers the current time on a Sunday at a fixed clock and checks the whole pill sits inside the grid. The tool-preview fixture takes the draft's end from `?end=`, and a case hovers the current time on a two-day draft starting today. Both fail without the change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/browser-test/grid.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/grid.tsx`
- `apps/web/src/features/calendar/browser-test/tool-preview.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/tool-preview.tsx`

## Prior art

_not recorded_
