---
pr: 13121
title: "fix(search): list service names in Cmd+K as plain as the cache's"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/queries/service-search.test.ts"
  - "apps/web/src/features/command/queries/service-search.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(search): list service names in Cmd+K as plain as the cache's

[#13121](https://github.com/macro-inc/macro/pull/13121), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

While the local cache is late to answer, Cmd+K and phone Search's name list also show names from the search service. Those rows kept the service's search block, so they showed the typed word highlighted, while rows from the cache never highlight. When a late cache answer took over a row both sources listed, the highlight vanished as the person watched it. `serviceResultItem` now lists the entity without its search block, so a row looks the same whichever source listed it, following the cache rows' precedent. Opening a row is unchanged: a name match carries no content location. A unit test feeds a service result with a highlighted name and expects the plain entity back; the agent guide notes it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/queries/service-search.test.ts`

## Prior art

_not recorded_
