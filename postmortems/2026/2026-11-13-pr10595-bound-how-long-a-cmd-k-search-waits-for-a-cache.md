---
pr: 10595
title: "fix(search): bound how long a Cmd+K search waits for a cache owner change"
date: 2026-11-13
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.ts"
  - "apps/web/src/lib/graphql-cache/host/retirable-host.ts"
  - "apps/web/src/lib/graphql-cache/host/types.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
severity: user-facing
source: enriched
---

# fix(search): bound how long a Cmd+K search waits for a cache owner change

[#10595](https://github.com/macro-inc/macro/pull/10595), merged 2026-11-13.

## Symptom

A Cmd+K search held during a cache owner handoff could stay on Searching indefinitely. New typing also left superseded searches pending.

## Root cause

The worker host suspended the search without a read deadline while ownership changed, and the projected list did not abort the preceding attempt.

## Fix

The cache host applies the ordinary read timeout to held searches. `projected-list.ts` bounds the pending indicator, aborts superseded searches, and can replay when the cache becomes ready.

## How it was found

_not recorded_

## Prevention

`worker-host.test.ts`, `QuickAccessSource.test.ts`, and `projected-list.test.ts` cover the handoff deadline, replay, and pending search behavior.

## Prior art

None found.
