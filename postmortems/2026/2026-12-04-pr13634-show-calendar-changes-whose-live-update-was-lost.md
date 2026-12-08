---
pr: 13634
title: "fix(calendar): show changes made elsewhere when their live update is lost"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/use-calendar-cache.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/use-calendar-cache.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): show changes made elsewhere when their live update is lost

[#13634](https://github.com/macro-inc/macro/pull/13634).

## Symptom

An open calendar showed an event created, edited, moved or deleted in Google Calendar, Outlook or on another device only when the live `refresh_calendar` notice for it arrived. When that notice was lost, the week stayed out of date until a reload, a reconnect, the browser coming online, or the tab being hidden for five minutes. On dev, where notices were not arriving, such changes reached the server's change log within about half a minute and never reached the open week.

## Root cause

With calendar reads on the local cache, the only path from a change on the server to an open week is a `CalendarChanges` delta, and every delta trigger is an event: a notice, a reconnect, coming online, a long hidden spell, a cache generation change, a read that must catch up. Nothing on the cache path ran on a timer, so one lost notice had no later trigger to make up for it.

## Fix

`CalendarSyncController.pollWhile` runs a delta 30 s after the last pass started, whatever started it, while its condition holds; `useCalendarCache` passes "the tab is visible and a view observes an occurrence query". Any pass (a notice's, a read's, a reconnect's) puts the next fallback off, so a tab whose notices arrive adds no requests while changes keep coming, and a hidden tab, or one showing no calendar events, sends none. Views that read occurrences include the rail's next-meeting badge, so in practice that is any visible desktop tab. Tabs of a browser share the cache, so each tab announces a pass that read the server on the cross-tab bus and the others put their fallback off, unless one still needs a pass of its own (a direct answer or notice its own passes have not covered, or a failed pass): one fallback request per browser per 30–35 s (each interval gets a fresh random 0–5 s, so two tabs rarely fire together and never keep doing so), the interval and visibility rule of the REST calendar list's Outlook poll, which cache reads do not run. It is one timer per browser, and it goes through the same delta, watermark, reset and caught-up rules as every other pass. A pass that finds nothing new while the cache is caught up now commits nothing: the commit would rewrite the same state and make every open view in every tab read again. Each `calendar.delta_sync` span now records `calendar.delta.trigger`.

## How it was found

Reported on dev after the cache rollout: an Outlook attendee copy changed by a Google organizer reached Macro's change log within 16 to 33 s, but the open week never updated until a reload; forcing a delta showed each change in 2 to 7 s.

## Prevention

`sync-controller.test.ts` runs the fallback 30 s after the last pass while due, puts it off after a notice's pass, runs none while not due or after disposal, and records each pass's trigger, including a pass run again for a request made during it. Two controllers that hear of each other's passes run one fallback per interval between them, a pass another tab completed puts the fallback off a full interval, but not while this tab holds an uncovered notice or its passes failed, and only passes that read the server are announced. It also checks that a pass finding nothing new commits only when a notice is outstanding or the cache is not yet fresh. `use-calendar-cache.test.ts` checks the condition follows tab visibility and whether a view observes occurrences, and that another tab's pass, not this tab's own, puts the fallback off.

## Prior art

- [#11958](https://github.com/macro-inc/macro/pull/11958): a poke reaches the screen only through its delta; a notice counts as not caught up until a delta reads the server after it. The fallback runs that same delta.
- [#13041](https://github.com/macro-inc/macro/pull/13041) removed idle-tab polls and focus refetches; the fallback runs only in a visible tab with a calendar view on screen.
- [#8696](https://github.com/macro-inc/macro/pull/8696) replaced per-observer 30 s polls with one interval per family; the fallback is one timer per cache.
- [#9267](https://github.com/macro-inc/macro/pull/9267): a server write that sent no poke left lists stale. The fallback also covers a notice that was never sent.
