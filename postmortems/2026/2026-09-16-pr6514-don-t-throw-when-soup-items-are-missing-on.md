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
source: backfilled
---

# fix(graphql): don't throw when soup items are missing on document open

[#6514](https://github.com/macro-inc/macro/pull/6514), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Live preview, properties, and activity reads assumed a full user.soup envelope and crashed when cache-and-network emitted only the user id.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/activity/queries/entity-query.test.ts`
- `apps/web/src/lib/queries/preview/tests/graphql.test.ts`
- `apps/web/src/lib/queries/properties/graphql/entity.test.ts`

## Prior art

_not recorded_
