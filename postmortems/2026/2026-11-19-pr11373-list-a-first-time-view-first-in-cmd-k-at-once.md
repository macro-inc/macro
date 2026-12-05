---
pr: 11373
title: "fix(search): list a first-time view first in Cmd+K at once"
date: 2026-11-19
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/history/graphql.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/tests/cached-view.test.tsx"
  - "apps/web/src/lib/queries/history/tests/graphql.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/history-view.graphql"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: enriched
---

# fix(search): list a first-time view first in Cmd+K at once

[#11373](https://github.com/macro-inc/macro/pull/11373), merged 2026-11-19.

## Symptom

A newly opened item could be absent from empty Command-K or arrive after the menu's first paint.

## Root cause

History upserts updated the REST cache and an overlay, while the GraphQL history projection still used an older `viewedAt`. The overlay could only reorder records already present.

## Fix

Write `viewedAt` into cached history records on open. If the record is absent, fetch it by ID after the history upsert and then apply the stamp.

## How it was found

_not recorded_

## Prevention

Add first-view and cold-cache cases in `lib/queries/history/tests/cached-view.test.tsx` and `graphql.test.ts`.

## Prior art

- [#5208](https://github.com/macro-inc/macro/pull/5208): Moved recent history and Quick Access onto the GraphQL cache.
