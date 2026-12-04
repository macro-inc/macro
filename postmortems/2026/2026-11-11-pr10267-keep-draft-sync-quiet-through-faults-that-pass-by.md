---
pr: 10267
title: "fix(email): keep draft sync quiet through faults that pass by themselves"
date: 2026-11-11
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-compose/browser-test/fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/sync-status-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/sync-status.browser.e2e.ts"
  - "apps/web/src/features/email-compose/components/draft-sync-status.tsx"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-compose/views/draft-sync-banner.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.test.tsx"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/queries/email/draft-sync.fuzz.test.ts"
  - "apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-queue.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-server.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-shared.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-world.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email): keep draft sync quiet through faults that pass by themselves

[#10267](https://github.com/macro-inc/macro/pull/10267), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Email drafts still showed failure UI when nothing needed the user's action,
and one real failure state could not be dismissed:

- A draft save the server answered with `INTERNAL` was failed at once, with a
  toast and a banner, until the user pressed Retry. Three saves failed this way
  in the last week, all after a server database pool timed out.
- Whenever the local cache was restarting, the composer showed an alert with
  Retry, although the cache retries by itself. 95% of restarts in the last week
  finished within 4 seconds.
- Pressing Retry or Retry discard could leave the banner on screen after the
  write went through. The client logged the underlying error once in the last
  week on the compose surface; the retry path does not log it, so that is a
  floor.

Draft sync has also regressed repeatedly without a test noticing, because each
piece was only tested alone.

## Fix

```text
draft write fails
  ├─ transport / HTTP 5xx ........ retried by the queue (unchanged)
  ├─ INTERNAL .................... retried twice in a row, then failed
  └─ any other refusal ........... failed at once (unchanged)

local cache not ready
  ├─ restarting, under 15 s ...... nothing shown
  ├─ restarting, 15 s or more .... quiet "waiting to sync" notice with Retry
  └─ needs a reload .............. alert with Reload (unchanged)
```

Both draft writes are safe to send again: a save is a full-state upsert under
its own handle and a delete is idempotent. The retry budget is small because
the head of the mutation queue blocks every write behind it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/fixture.tsx`
- `apps/web/src/features/email-compose/browser-test/sync-status-fixture.tsx`
- `apps/web/src/features/email-compose/browser-test/sync-status.browser.e2e.ts`
- `apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts`
- `apps/web/src/features/email-compose/views/draft-sync-banner.test.tsx`
- `apps/web/src/features/email-compose/views/email-compose.test.tsx`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/queries/email/draft-sync.fuzz.test.ts`
- `apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts`
- `apps/web/src/lib/queries/email/tests/draft-sync-queue.ts`
- `apps/web/src/lib/queries/email/tests/draft-sync-server.ts`
- `apps/web/src/lib/queries/email/tests/draft-sync-shared.ts`
- `apps/web/src/lib/queries/email/tests/draft-sync-world.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.test.ts`

## Prior art

_not recorded_
