---
pr: 5208
title: "fix(history): use graphql cache and refactor quick access"
date: 2026-07-27
area: "history"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/context/quickAccess/GraphqlQuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessProvider.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/graphql-items.ts"
  - "apps/web/src/lib/core/context/quickAccess/record-selection-items.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/record-selection-items.ts"
  - "apps/web/src/lib/core/context/quickAccess/record-selection-list.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/record-selection-list.ts"
  - "apps/web/src/lib/queries/history/graphql.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/keys.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/history.graphql"
severity: user-facing
source: enriched
---

# fix(history): use graphql cache and refactor quick access

[#5208](https://github.com/macro-inc/macro/pull/5208), merged 2026-07-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Move History to a GraphQL-backed data path in `lib/queries/history/graphql.ts` and update the history query wiring. Consolidate Quick Access on `QuickAccessSource.tsx` and remove the separate GraphQL Quick Access source and selection helpers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
