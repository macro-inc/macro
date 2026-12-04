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
source: enriched
---

# fix(calendar): open team out of office rows on their grid chip

[#9199](https://github.com/macro-inc/macro/pull/9199), merged 2026-10-30.

## Symptom

Selecting a team out-of-office row could anchor its details to either the sidebar or the grid. The grid chip could remain off-screen.

## Root cause

The sidebar navigated to the date and immediately selected against the sidebar row. A later chip mount could select the same occurrence again with a different anchor.

## Fix

Send the occurrence through the shared calendar focus context. Wait for and scroll to the chip before opening the card, with a timeout fallback.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/calendar-focus-target.test.tsx`, `components/CalendarSidebar.test.tsx`, and `features/calendar/components/CalendarViewContext.test.tsx` cover focus requests and fallback.

## Prior art

None found.
