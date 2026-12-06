---
pr: 6514
title: "fix(graphql): don't throw when soup items are missing on document open"
date: 2026-09-16
area: "graphql"
crates:
  - "web"
paths:
  - "apps/web/src/features/activity/queries/entity-query.test.ts"
  - "apps/web/src/features/activity/queries/select-entity-activity.ts"
  - "apps/web/src/lib/queries/preview/graphql.ts"
  - "apps/web/src/lib/queries/preview/tests/graphql.test.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity.test.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity.ts"
severity: user-facing
source: enriched
---

# fix(graphql): don't throw when soup items are missing on document open

[#6514](https://github.com/macro-inc/macro/pull/6514), merged 2026-09-16.

## Symptom

Preview, properties, and activity reads could crash while a GraphQL cache-and-network result contained only the user ID.

## Root cause

Their selectors dereferenced `data.user.soup.items` before the Soup selection was present.

## Fix

The activity selector uses optional access, and the preview and properties readers return unloaded when items are missing. The preview path can then use its REST fallback.

## How it was found

_not recorded_

## Prevention

`activity/queries/entity-query.test.ts`, `queries/preview/tests/graphql.test.ts`, and `queries/properties/graphql/entity.test.ts` cover a user envelope without Soup items.

## Prior art

None found.
