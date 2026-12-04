---
pr: 9199
title: "fix(calendar): open team out of office rows on their grid chip"
date: 2026-10-30
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-focus-target.test.tsx"
  - "apps/web/src/features/calendar-view/calendar-focus-target.ts"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): open team out of office rows on their grid chip

[#9199](https://github.com/macro-inc/macro/pull/9199), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

With "Show on calendar" checked, clicking a row in the sidebar's Team out of office list sometimes opened the details card beside the row and sometimes on the event's chip in the grid. `TeamOooUpcomingList` called `gotoDate` and then selected the event with the row as the anchor. In a week already on screen the chip was mounted, so nothing moved the card and it stayed beside the row. In any other week the chip mounted after the selection, and the grid's `eventDidMount` selected the event again with the chip. That usually happened before the card was painted, and sometimes after it, which showed as a jump. The chip was also never scrolled into view, so a card could open for an event below the visible hours.

## Fix

Search results, notifications and mentions already open an event on the grid through the calendar focus context. The active page goes to the date, waits for the chip, scrolls it into view and selects the event with the chip. Sidebar rows now use the same path for absences the overlay draws.

```
row click ─┬─ overlay hidden ─▶ gotoDate, select(row, 'agenda')               (unchanged)
           └─ overlay shown ──▶ gotoDate, focusOccurrence(occurrence, fallback)
                                  ├─ page mounts the chip ─▶ scroll it into view, select(chip)
                                  └─ no chip after 2 s ────▶ fallback: select(row, 'agenda')
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/calendar-focus-target.test.tsx`
- `apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx`
- `apps/web/src/features/calendar/components/CalendarViewContext.test.tsx`

## Prior art

_not recorded_
