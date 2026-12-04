---
pr: 13209
title: "fix(calendar): fill events with the color picked for their calendar"
date: 2026-12-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/month/MonthGrid.tsx"
  - "apps/web/src/features/calendar/browser-test/colors.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/colors.tsx"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaEventRow.tsx"
  - "apps/web/src/features/calendar/core/calendar-color.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-color.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-sources.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): fill events with the color picked for their calendar

[#13209](https://github.com/macro-inc/macro/pull/13209), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A color picked for a calendar in Settings → Calendar, or from the calendar sidebar, showed on its swatch, but the calendar's events showed a different one. The saved color was exact; the event stylesheet clamped every calendar color to a lightness of 0.67–0.72 and boosted its chroma, so a dark or pale pick landed near one of the suggested swatches (a navy `#1f3a93` rendered as `oklch(0.67 0.2 266)`, a mid blue).

## Fix

- A color the person picked, the calendar's own or the account's default, now fills its events exactly: week, day and month grid chips, phone month bars and agenda rows. `useCalendarSources` marks such a source `hasPickedColor`, and `calendarEventColorStyle` gives its events `--event-calendar-picked-color` beside `--event-calendar-color`; the stylesheet uses it as the fill.
- A provider's color (one never picked in Macro) keeps the evened-out fill, so calendars nobody recolored look as they did. A picked color can therefore look softer or darker than a provider calendar beside it; that is the color the person chose. Swatches, dots and the event details dot already showed the raw color and are unchanged.
- Event text follows the fill: white where white contrasts more with the event's final background than the dark ink does, judged by relative luminance (the WCAG measure), so tentative, unanswered and declined events, which tint the fill, get the text that suits them. A browser without math on color channels (`@supports`) keeps both the evened-out fill and the dark ink, exactly as before.
- The everyone-declined badge draws its mark in the event's fill instead of the surface color on filled chips, so it stays visible under white text; month dot chips, which have no fill, keep the surface color.
- `CalendarGrid` recolors every mounted piece of an event when a color changes. It recolored one element per event, so an event drawn in two weeks in Month kept the old color in one of them.
- The calendar color browser suite checks each event's rendered background and text color, not only its color variable: a hex typed into the sidebar picker, a saturated red that gets white text, a suggested swatch, a reset back to the provider's color, both weeks of an event in Month (`?view=month`), and in Settings → Calendar (its fixture now beside the same week) an account default, a calendar's own color over it, and a reset back to the account's.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/browser-test/colors.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/colors.tsx`
- `apps/web/src/features/calendar/hooks/use-calendar-color.test.tsx`

## Prior art

_not recorded_
