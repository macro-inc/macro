---
pr: 10888
title: "fix(graphql-cache): stop restarting a cache that cannot come back"
date: 2026-11-16
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-otel.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.test.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): stop restarting a cache that cannot come back

[#10888](https://github.com/macro-inc/macro/pull/10888), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Some browser tabs restarted their local GraphQL cache hundreds of times in a
single page session. Over 7 days of production spans:

- 57 page loads ran cache recovery a total of 465 times.
- Two page loads account for 61% of those runs.
- One tab restarted 127 times over 9 hours. Another restarted 155 times.

There are two separate loops.

**A tab whose build was superseded.** A newer build took the database over.
The coordinator never hands it back, but its refusals use
`owner-lock-unavailable`, which recovery treats as retryable. Each time the tab
became visible again, recovery rebuilt the GraphQL client against a
coordinator that refuses it. The reload prompt does not end the loop either:
the tab reloads by itself only when hidden while not editing text, and
otherwise waits for the user to accept.

**An engine that fails again after each restart.** In one case, Firefox lost
its engine every few minutes. Every restart succeeded, and that success reset
the backoff, so the loop never slowed or stopped.

Two telemetry gaps hid all of this:

- Every `graphql.cache_recovery` span reported success. `Telemetry.span(name,
  fn)` ends the span but does not record a thrown error.
- Cache failure telemetry carries only a substring-based `error_code`. One
  engine failure was labeled `wasm-instantiate` because its message contained
  "wasm", and nothing else says why the engine failed.

## Fix

```
cache-unavailable { superseded: true } ─┐
request refused (cache-superseded)     ─┼─> host retires with cache-superseded
cache-superseded broadcast             ─┘        │
                                                 v
                      recovery: never retried -> recovery-required (reload prompt)

owner lock / bootstrap / handoff failure -> recovery retries with backoff (max 30 s)
   ├─ restart fails outright      -> keep retrying (a lock may still free up)
   ├─ restart stays up for 60 s   -> relapse count and backoff reset
   └─ restart works, then fails
      before 60 s (relapse)       -> backoff keeps growing; stop after 10
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`
- `apps/web/src/lib/graphql-cache/telemetry.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts`
- `apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
