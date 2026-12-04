---
pr: 9161
title: "fix(cache): hand the database over while the old build is draining"
date: 2026-10-30
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/email-compose/components/draft-sync-status.tsx"
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/startup.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(cache): hand the database over while the old build is draining

[#9161](https://github.com/macro-inc/macro/pull/9161), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

A tab on a newer web build asks the older build's coordinator for the shared cache database over a BroadcastChannel and failed closed when no reply arrived within 1 s. The holder answered only while its coordinator was `active`; since cache parking (#8825) it starts draining its engine the moment its owner tab is hidden, which is exactly what opening the new tab does. The request landed mid-drain, got no answer, and the new tab turned its cache off for its whole lifetime: reads fell back to the network, but every email draft save and delete was refused ("Draft could not be synced", "Failed to delete draft"). The page-side recovery treated the coordinator's handoff-timeout rejection as unrecoverable, so it never retried and the compose banner offered no action.

In production, "cache reads unavailable after owner handoff timeout" went from 0/day to 15.8k/day (90 users) within three days of the first #8825 builds; 31–35 users/day ended a tab with its cache disabled; 1–4 users/day saw the draft toast.

## Fix

```
old build (holder)                         new build (asker)
active ──owner tab hidden──▶ draining ──drained──▶ parked
                                │
          request arrives here ─┘
          before: holder silent; asker fails closed after 1 s
          after:  holder replies "yield" and supersedes once drained;
                  asker re-asks every 1 s while its engine keeps
                  retrying the lock (~10 s budget)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts`
- `apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts`

## Prior art

_not recorded_
