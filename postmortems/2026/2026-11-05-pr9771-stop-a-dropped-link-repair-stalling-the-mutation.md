---
pr: 9771
title: "fix(graphql-cache): stop a dropped link repair stalling the mutation queue"
date: 2026-11-05
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): stop a dropped link repair stalling the mutation queue

[#9771](https://github.com/macro-inc/macro/pull/9771), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

An optimistic edit can stall the GraphQL mutation queue for a full minute. The save has already succeeded on the server, but the mutation stays pending until a 60 s timeout, and the queue is strict, so later edits wait behind it.

What a user would see: they change a tag and it shows at once, so nothing looks wrong. Later optimistic edits look applied but don't reach the server for up to a minute, and the incomplete relation the repair was meant to fix stays unrepaired after the timeout. It takes an entity whose cached property relation is incomplete, plus a reread in flight at the moment the save commits, so it should be uncommon. I haven't measured how often it happens in production.

Measured with `optimistic-mutations.spec.ts:452`, pinned to 4 CPUs with 8 workers. This was surfaced by running that suite in parallel:

| | Failures | Time to settle |
| --- | --- | --- |
| Before | 10 of 120 tests, all in one of the 4 variants (10 of its 30 runs) | 415 ms median; stuck runs 60.3-60.8 s (3 of 40) |
| Own key for every revalidation | 0 of 120 | |
| This change, own key for link repairs | 0 of 120 | |

## Fix

Traces of the failures all show the same order:

```
affected reread dispatched   urql marks the query's key as dispatched
save commits
link repair issued           same key, so urql silently drops it: no request
reread is fenced             returns no result, so nothing clears the mark
repair promise never settles -> the queue waits out QUEUE_REQUEST_TIMEOUT_MS
```

A link repair now gets its own operation key, so urql can't merge it with the reread.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`

## Prior art

_not recorded_
