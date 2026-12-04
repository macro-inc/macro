---
pr: 9194
title: "fix(calendar): expand the team out of office list from +N more"
date: 2026-10-30
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): expand the team out of office list from +N more

[#9194](https://github.com/macro-inc/macro/pull/9194), merged 2026-10-30.

## Symptom

Calendar's Team out of office sidebar stopped at ten rows, and the remaining-count label
did not open the rest.

## Root cause

 `TeamOooUpcomingList` sliced the upcoming list and rendered the count as static text.

## Fix

`apps/web/src/features/calendar-view/components/CalendarSidebar.tsx` adds an expand and
collapse button and a bounded scrolling list. It keeps the button visible after toggling
and closes an open details card if its anchor is removed.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx` covers the
expandable list.

## Prior art

- [#8152](https://github.com/macro-inc/macro/pull/8152): Keeps out-of-office detail cards anchored when their list changes.
