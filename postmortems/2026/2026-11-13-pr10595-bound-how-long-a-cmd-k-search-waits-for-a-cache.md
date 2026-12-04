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
source: backfilled
---

# fix(search): bound how long a Cmd+K search waits for a cache owner change

[#10595](https://github.com/macro-inc/macro/pull/10595), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

A typed Cmd+K search already sent is kept queued while the local cache moves between owners. While kept it had no deadline: if the old owner never drained, the search waited indefinitely and Cmd+K kept showing "Searching…". Each further keystroke also left the previous search pending in the host.

## Fix

- **Host deadline.** A kept typed search gets the ordinary read timeout from the moment reads are blocked, and fails with the same owner-handoff refusal as any other read. Resuming re-arms the normal timeout; parking (everything hidden) still pauses it, as for every read.
- **Bounded "Searching…".** Quick Access stops reporting a search as pending `UNANSWERED_SEARCH_LIMIT_MS` (12 s, just past the host's one-second budget plus read timeout) after the attempt started, whether it was refused or is still waiting. It still replays the search if the replacement engine arrives later.
- **Superseded searches.** `CacheHost.search` takes an optional `AbortSignal`. The projected list aborts a search when its query or buckets change, it is disabled, or it is disposed; the host then drops the pending entry and its timer, including one still waiting for the host to initialize. A superseded search is no longer recorded as a failed span.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/core/context/quickAccess/projected-list.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`

## Prior art

_not recorded_
