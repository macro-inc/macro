---
pr: 5258
title: "fix(property): optimistic update for graphql does not update the view"
date: 2026-07-28
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/properties/entity.test.tsx"
  - "apps/web/src/lib/queries/properties/entity.ts"
severity: user-facing
source: enriched
---

# fix(property): optimistic update for graphql does not update the view

[#5258](https://github.com/macro-inc/macro/pull/5258), merged 2026-07-28.

## Symptom

A GraphQL property save could leave a task's group unchanged until the grouped view
refreshed.

## Root cause

Grouped task views still read TanStack Query state, while queued property writes applied
optimism only to the GraphQL cache.

## Fix

`apps/web/src/lib/queries/properties/entity.ts` mirrors property changes into the Soup
query cache. It tracks active and queued saves so cache reconciliation waits for the
applicable writes to settle.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/properties/entity.test.tsx` checks mirrored optimism, delayed
reconciliation across multiple queued writes, early settlement while a later save is
pending, and invalidation on permanent failure.

## Prior art

None found.
