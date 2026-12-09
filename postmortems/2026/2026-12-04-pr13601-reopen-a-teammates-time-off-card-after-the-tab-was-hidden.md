---
pr: 13601
title: "fix(calendar): reopen a teammate's time off card after the tab was hidden"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-focus-target.ts"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/views/agenda/AgendaNavigation.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-bars.tsx"
  - "apps/web/src/features/calendar/browser-test/stubs/calendar-contexts.ts"
  - "apps/web/src/features/calendar/browser-test/team-ooo.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/team-ooo.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "apps/web/src/features/calendar/core/team-card-reopen.test.ts"
  - "apps/web/src/features/calendar/core/team-card-reopen.ts"
  - "apps/web/src/features/calendar/primitives/create-team-card-reopen.test.ts"
  - "apps/web/src/features/calendar/primitives/create-team-card-reopen.ts"
  - "apps/web/src/lib/queries/calendar/team-cache.ts"
  - "apps/web/src/lib/queries/calendar/tests/team-cache.test.ts"
severity: user-facing
source: written
---

# fix(calendar): reopen a teammate's time off card after the tab was hidden

[#13601](https://github.com/macro-inc/macro/pull/13601), opened 2026-12-04.

## Symptom

An open teammate's time off card closed on its own when its browser tab sat
in the background for 30 to 60 seconds; the person came back to a closed
card.

## Root cause

Team calendar data has a 60-second lease (`ensureTeamCalendarExpiry`,
`team-cache.ts`) so stale or revoked data is never shown, renewed by 30-second
refreshes that stop while the page is hidden. The lease then reset the data,
and the reset subscription closed every open teammate card, the same as for a
revoked share.

## Fix

The reset subscription now says when the lease itself ran out. The card it
closes is remembered and reopens where the page on screen draws it, without
paging the calendar, once an answer after the page is visible again lists its
occurrence. An answer that lands while hidden, a revoked share, any other
reset, and anything the person opens or asks for first all keep it closed.
The lease is unchanged.

## How it was found

Filed as a task; reproduced on dev by hiding a test account's calendar tab
with a teammate's card open, and traced to the lease with a logpoint on the
reset subscription.

## Prevention

The calendar browser suite's team out-of-office tests hide the page past the
lease over the real queries: the card reopens, a sync while hidden doesn't
spend the reopen, a revoked card stays closed, and a card the person replaced
stays closed. `create-team-card-reopen.test.ts`, `team-card-reopen.test.ts`
and `team-cache.test.ts` cover the memory, the answer rule and the lease flag.

## Prior art

- [#12120](https://github.com/macro-inc/macro/pull/12120): details closed when
  the page stopped drawing their occurrence; it kept a follow target and
  landed on the page's copy only once drawn, cleared by select, close and land.
- [#9199](https://github.com/macro-inc/macro/pull/9199): a team reset cancels
  in-calendar focus requests and a newer selection wins; the reopen follows the
  same rules.
- [#8150](https://github.com/macro-inc/macro/pull/8150): team resets close
  details because a revoked title must go; nothing may keep it without a
  refreshed answer.
- [#7741](https://github.com/macro-inc/macro/pull/7741): added the 60-second
  expiry to drop cached projections on revocation.
- Pattern: an open card tied to data that is cleared or replaced closes when
  the data leaves the page.
