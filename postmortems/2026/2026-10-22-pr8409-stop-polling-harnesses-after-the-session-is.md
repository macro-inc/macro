---
pr: 8409
title: "fix(harnesses): stop polling harnesses after the session is rejected"
date: 2026-10-22
area: "harnesses"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/harnesses/harnesses.test.tsx"
  - "apps/web/src/lib/queries/harnesses/harnesses.ts"
severity: user-facing
source: backfilled
---

# fix(harnesses): stop polling harnesses after the session is rejected

[#8409](https://github.com/macro-inc/macro/pull/8409), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Over 7 days (10-13 to 10-20), `web-app` sent 20,152 `/dss/harnesses` requests that got a 401. Of those, 16,940 (84%) came from one long-lived tab: an anonymous Ubuntu Firefox 157 client on a single build.

- **Steady rate for three days.** The tab sent about 1,425 per six hours from 10-14 ~21Z to 10-17 ~22Z ([traces](https://us5.datadoghq.com/apm/traces?query=service%3Aweb-app%20env%3Aprod%20%40http.status_code%3A401%20%40http.url_details.path%3A%22%2Fdss%2Fharnesses%22&start=1791849600000&end=1792540800000&historicalData=true)). That is one request every 15.2 seconds, the hook's `refetchInterval`.
- **It also drove token refresh rejections.** The same tab sent 4,239 `/auth/jwt/refresh` 400s, about 40% of all of them that week. That is one per four polls: `fetchWithToken` latches a rejected refresh for 60s, then tries the refresh again.
- **It did almost nothing else.** Every other endpoint from that tab had 24 or fewer 401s, so the poll alone kept it busy.

## Fix

- `apps/web/src/lib/queries/harnesses/harnesses.ts`: `refetchInterval` is now a function. It returns `false` while the query's latest error is `UNAUTHORIZED`, and 15s otherwise. TanStack recomputes the interval on every query update.
  - **Why only on `UNAUTHORIZED`:** `fetchWithToken` only surfaces `UNAUTHORIZED` after a definitive refresh rejection. Transient refresh failures surface as other errors, and those keep polling.
  - **How polling resumes:** `invalidateAllAfterLogin` invalidates every query after login, and reconnect invalidation also refetches. The next successful fetch clears the error and polling starts again.
- `apps/web/src/lib/queries/harnesses/harnesses.test.tsx`: a regression test with a real `QueryClient` and fake timers.
  - A 401 is fetched once and not polled again over 60s. On `main` it is polled 5 times.
  - After an invalidation succeeds, polling resumes.
  - A control case: a non-auth error keeps polling.

## How it was found

_not recorded_

## Prevention

- The new test fails on `main` (`expected "vi.fn()" to be called once, but got 5 times`) and passes with the fix.
- The consumer suites pass: `features/settings/Harness.test.tsx`, `Agents.test.tsx` and `features/agents-view` (25 files, 273 tests).
- `bun run type-check`, biome, and `just check` all pass.

## Prior art

_not recorded_
