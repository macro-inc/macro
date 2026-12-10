---
pr: 746
title: "fix(graphql-cache): back off reconnecting a coordinator that keeps ending"
date: 2026-12-10
area: "graphql-cache"
crates:
  - "apps/web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/registration-retry.test.ts"
  - "apps/web/src/lib/graphql-cache/host/visible-timeout.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-otel.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/effect-worker-transport.ts"
  - "apps/web/src/lib/graphql-cache/worker/startup.ts"
  - "apps/web/src/lib/queries/calendar/graphql/sync-controller.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/sync-controller.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/use-calendar-cache.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/use-calendar-cache.ts"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/navigation.md"
  - "postmortems/2026/2026-12-10-pr746-back-off-reconnecting-a-coordinator-that-keeps-ending.md"
severity: user-facing
source: written
---

# fix(graphql-cache): back off reconnecting a coordinator that keeps ending

[#746](https://github.com/macro-inc/macro-internal/pull/746).

## Symptom

In some Safari tabs the cache coordinator restarted up to four times a second
for twenty minutes or more. The calendar stopped picking up changes, its delta
pass failed on every restart, and the tab read calendar ranges from the server
about once per restart, enough to multiply that read's whole volume for an hour.

## Root cause

In those tabs each new coordinator lived about a quarter second: the page
connected, was elected, opened its engine, and some 85 ms later the
coordinator's Web Lock was freed, so the page saw it end. Only WebKit browsers
do this; why WebKit frees the lock is still unknown.

The page host counted coordinator reconnects only until a handshake, so it
reconnected at once, forever. Each reconnect announced a cache reset, so every
live view reread. The calendar treated that reset as stale data: a delta pass
after its 250 ms debounce, and a server read of the sync status (a
`CalendarOccurrences` page), once per restart. Its delta backoff only covered
its own retries, so these new signals ignored it.

## Fix

A restart soon after the last reconnects at once the first time, then waits
1, 2, 4… up to 30 s (a hidden page until it is shown), suspended, so requests
use the network meanwhile; the handshake after a wait recovers what was refused
as after an outage. A connection that lasted a minute resets the count, like
the page's own cache recovery. Calendar passes that a reconnect, cache reset or
poll asks for wait out a failed pass's backoff, which now keeps doubling to
30 s. A cache reset no longer reads the sync status. Restart events record the
reason, count, backoff, uptime and whether the page was hidden.

## How it was found

The calendar rollout's health checks found tabs with over 1,000 delta errors in
ten minutes. In production, about 68,000 of 71,000 restart errors in a week
came from the page's watch of the coordinator's lock, none from a ping timeout
or a closed connection; restarts landed about 250 ms apart, each after an
election and an engine start, and 99% were in Safari. Real Safari 26.6 did not
reproduce it on a fresh start, reload, back and forward, two tabs, a hidden
minute, or a coordinator ended on purpose, and Playwright's Linux WebKit has no
OPFS to run the cache.

## Prevention

Host tests drive a coordinator that dies after each handshake. They check the
wait grows, resets after a healthy minute, ends when a hidden page is shown and
is followed by a refetch, and that two minutes of coordinators that die a
quarter second in reread views 8 times (479 before). A calendar hook test
checks that 120 cache resets read the sync status once (121 before), and a
controller test bounds the passes they ask for. The restart events' reason and
uptime tell whether a fix for WebKit's trigger has landed.

## Prior art

- [#8472](https://github.com/macro-inc/macro/pull/8472) recovered Safari
  coordinator restarts without discarding pending writes; recovery had no rate.
- [#10888](https://github.com/macro-inc/macro/pull/10888) backed off the page's
  own cache recovery (30 s cap, healthy after a minute); this uses the same curve.
- [#11971](https://github.com/macro-inc/macro/pull/11971) made coordinator
  restarts retryable; its budget reset on every handshake.
- [#12023](https://github.com/macro-inc/macro/pull/12023) and
  [#12203](https://github.com/macro-inc/macro/pull/12203) kept the cache from
  turning off or wedging after faults, which left a looping coordinator looping.
- [#14001](https://github.com/macro-inc/macro/pull/14001) kept views mounted
  through the same Safari restarts, but not their rereads.
