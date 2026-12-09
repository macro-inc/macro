---
pr: 12526
title: "fix(search): drop items deleted elsewhere from cached search results"
date: 2026-12-01
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/search-result-deletions.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/index.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "docs/agent-guide/soup-live-updates.md"
severity: user-facing
source: enriched
---

# fix(search): drop items deleted elsewhere from cached search results

[#12526](https://github.com/macro-inc/macro/pull/12526), merged 2026-12-01.

## Symptom

A document deleted in another client could stay visible in cached search results until refetch.

## Root cause

Realtime deletion removed it from the normalized cache, but search results used a separate TanStack Query cache that only the local delete handled.

## Fix

Run `dropDeletedSearchResults` on subscription update batches. Remove entities from cached search pages by type and ID while allowing in-flight searches to continue.

## How it was found

_not recorded_

## Prevention

Cover realtime deletion in `apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts`.

## Prior art

None found.
