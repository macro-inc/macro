---
pr: 13176
title: "fix(graphql-cache): stop reporting expected cache cancellations"
date: 2026-12-02
area: "graphql-cache"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/lib/core/util/fireAndForget.test.ts"
  - "apps/web/src/lib/core/util/fireAndForget.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/host/navigation-error.ts"
  - "apps/web/src/lib/queries/channel/directory-departures.test.ts"
  - "apps/web/src/lib/queries/channel/directory-departures.ts"
  - "apps/web/src/lib/queries/channel/directory-reconcile.test.ts"
  - "apps/web/src/lib/queries/channel/directory-reconcile.ts"
  - "apps/web/src/lib/queries/channel/directory.test.tsx"
  - "apps/web/src/lib/queries/channel/directory.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): stop reporting expected cache cancellations

[#13176](https://github.com/macro-inc/macro/pull/13176), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

The "Cache Host Disposed" log alert fires on almost every page navigation and sign-out. Over three days, about 1,200 of the matching browser logs were expected cancellations: a page leaving rejects its cache work with `CacheNavigationError`, and `fireAndForget` and the channel directory sent those rejections to `Telemetry.error`. Most of the remaining prod volume (`CacheHostDisposedError` on `graphql-cache-subscriptions`) is a sign-out race. A stale login cookie warms the cache early. The session check then disposes the host while `startSubscriptions` still waits on the CRM owner read, so that read rejects with `host-disposed`.

## Fix

```
rejection ─▶ isCacheNavigationCancellation?
              ├ CacheNavigationError
              ├ admitted-enqueue-uncertain, cause CacheNavigationError
              └ CombinedError, no GraphQL errors, networkError is either of the above
             yes ─▶ not reported      no ─▶ Telemetry.error (unchanged)
```

`startSubscriptions` stays quiet only when its host was already retired (client cleared, host replaced, or host gone) and the error is a disposal or a navigation cancellation. A `CacheHostDisposedError` from the host that still serves is reported as before. The `hasLoginCookie()` early warm-up is untouched.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/fireAndForget.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/queries/channel/directory-departures.test.ts`
- `apps/web/src/lib/queries/channel/directory-reconcile.test.ts`
- `apps/web/src/lib/queries/channel/directory.test.tsx`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
