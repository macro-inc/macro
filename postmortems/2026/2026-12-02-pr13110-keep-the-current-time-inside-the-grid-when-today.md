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
source: enriched
---

# fix(calendar): keep the current time inside the grid when today is the first day

[#13110](https://github.com/macro-inc/macro/pull/13110), merged 2026-12-02.

## Symptom

Hovering the current-time marker could clip its expanded label when today was the first column in a calendar grid.

## Root cause

The expanded pill opened left into FullCalendar's hour gutter, which was narrower than the label.

## Fix

`calendar.css` opens the first-column label inside the column. The same positioning applies to Day view and to the event preview grid.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/browser-test/grid.browser.e2e.ts` and `tool-preview.browser.e2e.ts` cover both grid surfaces.

## Prior art

None found.
