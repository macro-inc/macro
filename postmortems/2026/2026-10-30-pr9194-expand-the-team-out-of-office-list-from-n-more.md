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
source: backfilled
---

# fix(calendar): expand the team out of office list from +N more

[#9194](https://github.com/macro-inc/macro/pull/9194), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Calendar's Team out of office list stops at ten upcoming rows and ends with a plain-text `+N more` that does nothing, so a team with a lot of time off has absences you can't reach from the sidebar.

## Fix

- `+N more` in `TeamOooUpcomingList` (`CalendarSidebar.tsx`) is now a button that shows every upcoming row, and `Show less` collapses the list again. Wording and behavior follow the email participants list (`+N more` / `Show less`). It is a ghost `xs` Button with `aria-expanded`, as on the CRM pipeline cards.
- Expanded, the rows scroll inside a 30rem region. That is about twelve busy-only rows or ten titled ones, so expanding always shows at least part of a new row, and the sidebar's other sections stay one scroll away. The button sits outside the region and stays visible.
- The section is the last thing in the sidebar, so the longer list pushed the focused button below the fold. Toggling now scrolls the button back into view, keeping the sidebar's bottom inset below it.
- `Show less` closes an open details card if collapsing removes the row it is anchored to. A pointer press already closed it as an outside interaction, but Enter left it pointing at a detached row.
- Rows behave as before: Key reconciliation keeps the same row nodes, so the active row stays highlighted and the details card's anchor stays attached through the 30-second poll.
- The expanded choice is local state that survives refetches and count changes. If the list drops to ten or fewer rows, the button hides and every row shows. If it grows again, it comes back the way it was left. Closing the narrow-pane overlay sidebar unmounts it, so on reopen the list starts collapsed. The Calendars section's open state resets the same way.
- Component tests cover the collapsed, expanded and collapsed-again states, a row past the tenth, a refetch while expanded, the count falling to the cap and rising again, and Show less closing or keeping an open card. The calendar agent guide describes the behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx`

## Prior art

_not recorded_
