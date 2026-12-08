---
pr: 13787
title: "fix(calendar): give the keyboard back to Search when Escape closes its results"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/header/header.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/soup-search.ts"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
severity: user-facing
source: written
---

## Symptom

In a calendar wide enough to show the header's Search field, Escape pressed
inside its results closed them and left keyboard focus on the page body. The
next Tab started again from the top of the page instead of going on from
Search. This happened from the preview of an event outside the calendar's
range, which takes focus when it opens, and from the results after a press on
them.

## Root cause

`dismissSearch` closed the results popup, which unmounted the element that
held focus. It handed focus back only in the collapsed header, where it
focuses the Search icon. In the inline layout nothing took focus, so the
browser dropped it to the body and lost its place in the Tab order.

## Fix

`dismissSearch` notes whether focus was inside the results before it closes
them. In the inline layout it then focuses the field. A flag skips the field's
focus handler for that call, so the results don't open again. With the field
focused and the results closed, Enter and the arrows no longer act on the
rows still loaded behind them: an arrow opens the results again. Escape in
the field itself is unchanged: the shared `SearchBar` lets go of focus, and
Tab goes on from the field.

## How it was found

A keyboard walk of the calendar header on dev after the header's translation
changes.

## Prevention

`header.browser.e2e.ts` presses Escape from inside the results in the inline
and collapsed layouts. It checks that focus lands on the field or the Search
icon and that the results stay closed. Then, in the inline layout, it checks
that Enter leaves them closed, an arrow opens them, and Tab after a second
Escape goes on to the field's next control. It fails without the fix.

## Prior art

- [#13588](https://github.com/macro-inc/macro/pull/13588) kept the collapsed
  header's Search icon mounted so Escape could focus it, and left the inline
  layout to the field. This covers what the results held.
- [#13659](https://github.com/macro-inc/macro/pull/13659) and
  [#13716](https://github.com/macro-inc/macro/pull/13716) gave focus back when
  a find bar closes. The same lesson: whatever unmounts the focused element
  hands focus on.
- [#13391](https://github.com/macro-inc/macro/pull/13391) returned focus to
  the list when clearing a search removed the focused control.
- [#10894](https://github.com/macro-inc/macro/pull/10894) set where a list
  header's Escape sends focus. The calendar keeps its own `dismissSearch`.
