---
pr: 405
title: "fix(calendar): keep the phone calendar responsive while the cache starts"
date: 2026-12-09
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-view.test.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar-view/views/CalendarPagePreloads.tsx"
  - "apps/web/src/features/calendar/components/StagedCalendarPages.tsx"
  - "apps/web/src/features/calendar/core/page-staging.test.ts"
  - "apps/web/src/features/calendar/primitives/create-page-staging.ts"
  - "apps/web/src/features/calendar/primitives/create-visible-page-load.ts"
  - "apps/web/src/lib/queries/calendar/calendars.ts"
  - "apps/web/src/lib/queries/calendar/graphql/backfill.ts"
  - "apps/web/src/lib/queries/calendar/graphql/network.ts"
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/readiness.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/backfill.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/native-readiness.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/network.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/range.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/use-calendar-cache.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/viewport.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/use-calendar-cache.ts"
  - "apps/web/src/lib/queries/calendar/graphql/viewport.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-fallback.test.tsx"
  - "apps/web/src/lib/queries/persistence-scopes.mobile.test.ts"
  - "apps/web/src/lib/queries/persistence-scopes.ts"
  - "apps/web/src/lib/queries/persistence.test.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-09-pr405-keep-the-phone-calendar-responsive-while-the-cache-starts.md"
severity: user-facing
source: written
---

# fix(calendar): keep the phone calendar responsive while the cache starts

[#405](https://github.com/macro-inc/macro-internal/pull/405).

## Symptom

On the iOS app with a large calendar account, opening the calendar froze the
app. Every relaunch froze again on opening it; only reinstalling the app (which
wipes its saved data) let the calendar open, until the saved data grew back.

## Root cause

Opening the calendar asked for far more than the visible week, all of it over
the native bridge while the native cache was still opening:

1. The iOS web view has no `requestIdleCallback`, so page staging built the six
   hidden pager pages in consecutive frames, and `CalendarPagePreloads` started
   all ten ranges at once.
2. The phone apps save every range the pager read (the `calendar` query scope,
   seven days) and restore them stale at launch, so each launch revalidated all
   ten at once. The app version busts that store, but the next launch saved all
   ten again.
3. Reads, delta sync, the sync-status read (written through the cache) and the
   25-month backfill all started before the cache had opened, queueing behind
   its startup. Past the one-second deadline each range read the server too,
   while its cache fill kept fetching and committing pages: tens of MB crossing
   the bridge and parsed on the iOS main thread.
4. `calendar.occurrences.read` was perf-sampled, so most of these opens left no
   trace.

## Fix

- On the phone apps, a cache that has not opened is not asked: viewports and the
  calendar list read the server at once, and a viewport whose server read fails
  reads its range once the cache opens. When the server wins a range's race,
  its cache fill stops and its page requests end (urql ignores a `fetchOptions`
  signal, so the request is torn down instead); a reread of a cache change
  still lets its late page commit.
- Sync, the sync-status read and backfill wait for the cache to finish
  starting; the status read goes through the network-only client; backfill
  waits one chunk delay.
- Hidden pages and preloads wait for the visible page to load, judged a task
  after a view change so the query's state for the range it left never counts; staging waits
  180 ms after a paint where there is no idle callback; on the phone apps, until
  the cache serves a week from its own records, only the visible page's two
  neighbors build and no ranges preload (a cache that answers but fills slowly
  would send every preloaded week to the server too).
- The phone apps save only the range holding now, so a launch restores and
  rereads one range.
- Native opens before the cache answers always keep `calendar.occurrences.read`,
  with whether the host had opened and answered, the wait, the fallback reason
  and the outcome.

Desktop web and the Mac app keep their reads, sync and persistence; only page
staging and preloads wait for the visible page, as on the phones.

## How it was found

A user report from the iOS app, production traces of calendar opens going
silent while the cache started, and a WebKit harness with a fake native bridge
counting ranges, bridge bytes and frame gaps on open.

## Prevention

- `native-readiness.test.ts` and `range.test.ts`: a phone read of an unopened
  cache asks nothing and reads the server at once; a desktop host still queues.
- `viewport.test.ts`: the gap fill ends when the server answers only on phones.
- `persistence-scopes.mobile.test.ts`: a launch holding ten large saved ranges
  restores only the one holding now.
- `page-staging.test.ts`: nothing builds while paused or out of reach, without
  polling, and a view change waits for the new range; `cache-fallback.test.tsx`: only a week the cache answered itself
  counts as served; `use-calendar-cache.test.ts` and `network.test.ts` cover the
  network-only status read and requests ending on abort.

## Prior art

- [#14420](https://github.com/macro-inc/macro/pull/14420) `postmortems/2026/2026-12-06-pr14420-build-only-the-visible-page-when-the-calendar-opens.md`: building all seven pager pages on open burned the shared one-second cache deadline; off-screen pages moved to idle staging, which Safari and the iOS app lack.
- [#14435](https://github.com/macro-inc/macro/pull/14435) `postmortems/2026/2026-12-07-pr14435-build-only-the-visible-page-when-the-view-changes.md`: a view change remounted every built grid in one task; staging resets per view.
- [#10465](https://github.com/macro-inc/macro/pull/10465): the phone apps' seven-day `calendar` query persistence, restored stale and revalidated at launch.
- [#12523](https://github.com/macro-inc/macro/pull/12523) `postmortems/2026/2026-12-01-pr12523-one-not-ready-policy-for-soup-and-calendar-reads.md`: calendar reads race the server after one second, and the cache path keeps running unless stopped.
- [#13492](https://github.com/macro-inc/macro/pull/13492) `postmortems/2026/2026-12-04-pr13492-stop-rebuilding-every-event-chip-while-the-cache.md`: background hydration woke calendar queries and stalled input during backfill.
- [#14916](https://github.com/macro-inc/macro/pull/14916) `postmortems/2026/2026-12-08-pr14916-recover-native-cache-after-latched-physical-reset.md`: older native binaries cannot recover a latched cache, so the fix must work over the air.
- [#12243](https://github.com/macro-inc/macro/pull/12243) and [#11797](https://github.com/macro-inc/macro/pull/11797): background writes serialize ahead of foreground reads on the single native cache lock, and timed-out IPC keeps its queued work.
- [#9537](https://github.com/macro-inc/macro/pull/9537) `postmortems/2026/2026-11-04-pr9537-stop-failing-native-cache-commands-that-still.md`: IPC deadlines in `tauri-host.ts` misfire during main-thread stalls, so mutating commands carry no frontend timeout.
