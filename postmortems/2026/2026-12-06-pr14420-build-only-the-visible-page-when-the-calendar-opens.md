---
pr: 14420
title: "fix(calendar): build only the visible page when the calendar opens"
date: 2026-12-06
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/skills/instrumentation/SKILL.md"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar/browser-test/pager/fixture.tsx"
  - "apps/web/src/features/calendar/browser-test/pager/index.html"
  - "apps/web/src/features/calendar/browser-test/pager/pager.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/pager/port.ts"
  - "apps/web/src/features/calendar/browser-test/pager/vite.config.ts"
  - "apps/web/src/features/calendar/browser-test/playwright.config.ts"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/components/StagedCalendarPages.tsx"
  - "apps/web/src/features/calendar/core/page-staging.test.ts"
  - "apps/web/src/features/calendar/core/page-staging.ts"
  - "apps/web/src/features/calendar/primitives/create-page-staging.ts"
  - "apps/web/src/observability/flow.test.tsx"
  - "apps/web/src/observability/flow.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): build only the visible page when the calendar opens

[#14420](https://github.com/macro-inc/macro/pull/14420).

## Symptom

Opening the calendar took about two seconds before the week showed its
events. On dev, the grid painted at about 1.0 s and events appeared at
1.8–2.7 s.

## Root cause

The pager keeps seven page frames, and since #12538 every frame holds a real
FullCalendar grid. `Workspace` rendered all seven `CalendarPeriodPage`s in one
`<For>`, so all seven grids mounted in the task that opened the calendar.
That task blocked the main thread for about a second. The page anyone could see
waited for six grids nobody could see yet. The blocked thread also counted
against the calendar reads' shared one-second cache read deadline (#12523), so
every week read on open passed the deadline and started a server race it did
not need.

## Fix

`StagedCalendarPages` builds only the visible page when the pager opens, and
builds the others one per idle callback, nearest first. Next, Previous and
Today build the incoming page in the update that moves to it, so it never
paints empty. A swipe started before its neighbour is built builds it on the
first scroll sample that shows any of it; a phone can show that edge empty for
the frames the mount takes. Built pages stay built. Pages built off screen render inside
`OutsideFlow`, so their loads no longer hold the view's flow open. Idle builds
wait while the pager moves, and each is a `calendar.page.build` span in the
view's trace.

## How it was found

User report, then CPU profiles and `view.view-calendar` traces of cold opens
on dev.

## Prevention

- `page-staging.test.ts` checks the build order and the machine's transitions.
- `pager.browser.e2e.ts` drives the real pager over real grids with idle time
  held. The open builds one page. Next, Previous and Today right after open
  never paint a frame without a grid; swipes at 390 px land on a built page
  in every sampled frame, and no idle build runs while a finger moves the
  pager.
- `flow.test.tsx` checks that a load under `OutsideFlow` never holds the
  enclosing flow open.

## Prior art

- [#12247](https://github.com/macro-inc/macro/pull/12247): rendered lightweight
  projections in the off-screen slots during navigation.
- [#12538](https://github.com/macro-inc/macro/pull/12538): replaced those
  projections with real grids in every slot, which made all seven mount at
  open. This fix keeps the real grids and staggers when they mount.
- [#12523](https://github.com/macro-inc/macro/pull/12523): the shared not-ready
  policy and its cache read deadline, which a blocked main thread spends.
- [#13492](https://github.com/macro-inc/macro/pull/13492),
  [#13613](https://github.com/macro-inc/macro/pull/13613): the same kind of cost
  (event chips rebuilt on every answer), after open rather than during it.
- [#10465](https://github.com/macro-inc/macro/pull/10465): opened mobile
  Calendar without loading skeletons. Its open still mounted every slot.
