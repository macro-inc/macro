---
pr: 12132
title: "fix(graphql-cache): keep a page's cache through an unanswered read and a taken lock"
date: 2026-11-25
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): keep a page's cache through an unanswered read and a taken lock

[#12132](https://github.com/macro-inc/macro/pull/12132), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A two-build fault run in real browsers found two ways a page ends up without a cache although nothing is wrong with its database.

- **An authority read goes unanswered.** When any other read times out, the page pings its coordinator and connects again if nothing answers. An authority read skipped that: on a connection that had gone silent it was asked three times over, and then the page dropped its host. A hidden page did the same before it could connect again.
- **A dead engine looks alive.** The coordinator looks for a silent engine by the name of the owner lock. When the engine of another build takes the freed lock, the dead one seems to be still there, so its page keeps a host that never answers.

## Fix

- An authority read that times out waits for the ping that its timeout started, before it counts as unanswered. The ping's deadline passes only while the page is visible, and disposing the host ends it.
- `engine-ready` says which client holds the owner lock (`ownerLockClientId`), and the coordinator looks for that client. It ends a dead engine as before.
- When another build held the lock at either look, the replacement opens the database as it is, because the other build has used it since. Only a lock nobody holds still calls for a recovery wipe.

A coordinator serves only pages of its own build, so both sides of the new field ship together and the protocol version stays.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`
- `apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts`

## Prior art

_not recorded_
