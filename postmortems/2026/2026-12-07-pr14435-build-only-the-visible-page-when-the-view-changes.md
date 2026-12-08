---
pr: 14435
title: "fix(calendar): build only the visible page when the view changes"
date: 2026-12-07
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarPagerContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.tsx"
  - "apps/web/src/features/calendar/components/StagedCalendarPages.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): build only the visible page when the view changes

[#14435](https://github.com/macro-inc/macro/pull/14435).

## Symptom

Switching between Day, Week and Month was slow: on dev the new view's events
showed 0.6 to 2.6 s after the click.

## Root cause

Every one of the pager's seven slots holds a real FullCalendar grid (#12538),
and `CalendarPageRenderer` remounts its grid when the view type changes. A
switch therefore remounted every built grid in the task that handled the click,
and the visible page waited for six grids nobody could see. `changeView` also
reset the pager's slots around the current date in one update and changed the
view in the next, so every built grid first moved to new dates in the old view
and was then remounted anyway.

## Fix

The page staging from #14420 is keyed on the view: a view change starts it
over, so only the visible slot remounts and the others build one per idle
moment while the pager is still, nearest first. `changeView` resets the pager
and changes the view in one batched update. A switch is a `calendar.view`
interaction, and the idle builds after it are spans in its trace.

## How it was found

User report, then timed view switches and CPU profiles on dev.

## Prevention

`CalendarPagerContext.test.tsx` changes the view on a date away from today and
checks the pager shows the new view on that date in one update, with the view
change's trace, and fails when the view moves outside that update. The browser
suite that also checked one built page per switch was removed from the repo
with the other stubbed calendar suites (#14544).

## Prior art

- [#14420](https://github.com/macro-inc/macro/pull/14420): the same cost on
  open; added the staging this change restarts on a view change.
- [#12538](https://github.com/macro-inc/macro/pull/12538): put a real grid in
  every slot, which made a view change remount seven grids.
- [#12247](https://github.com/macro-inc/macro/pull/12247): earlier lightweight
  projections in the off-screen slots, replaced by #12538.
- [#7266](https://github.com/macro-inc/macro/pull/7266): queued the active
  grid's view and date changes; the remount of the other slots stayed.
- [#12523](https://github.com/macro-inc/macro/pull/12523): the cache read
  deadline that a long switch task spends.
