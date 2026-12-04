---
pr: 8407
title: "fix(notifications): stop re-requesting a failed notification page"
date: 2026-10-22
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications/notification-source.ts"
  - "apps/web/src/features/notifications/tests/notification-source-pagination.test.tsx"
severity: user-facing
source: backfilled
---

# fix(notifications): stop re-requesting a failed notification page

[#8407](https://github.com/macro-inc/macro/pull/8407), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Over 7 days (10-13 to 10-20), `web-app` sent 110,451 browser requests to `/notification/user_notifications` that got a 401 ([401 traces](https://us5.datadoghq.com/apm/traces?query=service%3Aweb-app%20env%3Aprod%20%40http.status_code%3A401&start=1791934200000&end=1792539000000&historicalData=true)). Here is where they came from:

- **One tab sent 102,386 of them (93%).** One signed-in user, Linux Chrome, build `9a4ca465`. It ran on 10-18 from 12:08Z to about 15:00Z at roughly 9 requests per second ([spike window](https://us5.datadoghq.com/apm/traces?query=service%3Aweb-app%20env%3Aprod%20%40http.status_code%3A401%20%40http.url_details.path%3A%2A%2Fuser_notifications%2A&start=1792324800000&end=1792337400000&historicalData=true)). Every request asked for the same page with a cursor. The session had expired and the refresh was rejected, so each one got a 401.
- **About 5.9k came from an anonymous automated WebKit client.** It remounted the whole shell every ~620ms on 10-14. That is a separate issue, not fixed here.
- **The remaining 2,160 were spread across 279 users.**

The loop is still on `main` today. The old build only changed the call site, not the behavior.

## Fix

- `apps/web/src/features/notifications/notification-source.ts`: the eager-pagination effect returns early while `notificationsQuery.error` is set. The next successful fetch clears the error and pagination resumes. That fetch can come from window focus (`refetchOnWindowFocus: 'always'`), invalidation, reconnect or remount. A single transient non-auth failure still gets the one automatic retry from the global query client.
- `apps/web/src/features/notifications/tests/notification-source-pagination.test.tsx`: a regression test that drives the real REST `useInfiniteQuery` facade with a `QueryClient`. Page 1 has a cursor and page 2 returns `UNAUTHORIZED`. On `main` the test fails: 58 requests in about 80ms instead of 2. With the fix, the failed page is requested once, and after a successful refetch pagination resumes and loads page 2.

## How it was found

_not recorded_

## Prevention

- The new test fails on `main` (`expected "vi.fn()" to be called 2 times, but got 58 times`) and passes with the fix.
- In `apps/web`, all 154 tests in `vitest --project notifications` pass, and the 44 tests in `vitest --project queries src/lib/queries/notification` pass.
- `bun run type-check`, biome on the changed files, and `just check` all pass.

## Prior art

_not recorded_
