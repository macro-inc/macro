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
source: enriched
---

# fix(search): list service names in Cmd+K as plain as the cache's

[#13121](https://github.com/macro-inc/macro/pull/13121), merged 2026-12-02.

## Symptom

A name result in Command K or phone Search could briefly highlight the typed term and then lose the highlight when the cache replaced it.

## Root cause

`serviceResultItem` preserved search metadata for the service's name hits, while equivalent cache rows had no such metadata.

## Fix

`service-search.ts` returns a plain entity for the name result. Its presentation stays consistent when the cache result arrives.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/queries/service-search.test.ts` verifies that a highlighted service name becomes a plain item.

## Prior art

- [#13097](https://github.com/macro-inc/macro/pull/13097): Added the fallback search service results when the cache is late.
