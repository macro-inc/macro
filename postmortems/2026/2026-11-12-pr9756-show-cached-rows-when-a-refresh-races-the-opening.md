---
pr: 9756
title: "fix(databases): show cached rows when a refresh races the opening read"
date: 2026-11-12
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-database/queries/view-rows.test.ts"
  - "apps/web/src/features/block-database/queries/view-rows.ts"
  - "apps/web/src/lib/core/util/abort-signal.ts"
  - "apps/web/src/lib/queries/database-sql/create-database-sql-query.test.ts"
  - "apps/web/src/lib/queries/database-sql/create-database-sql-query.ts"
  - "apps/web/src/lib/queries/database-sql/graphql-source.ts"
  - "apps/web/src/lib/service-clients/service-storage/database-view-rows.ts"
severity: user-facing
source: enriched
---

# fix(databases): show cached rows when a refresh races the opening read

[#9756](https://github.com/macro-inc/macro/pull/9756), merged 2026-11-12.

## Symptom

Opening a database showed a loading skeleton even when the first page was cached.

## Root cause

A live catch-up request or change notification could replace the opening cache-and-network read before it published the cached result.

## Fix

`createDatabaseViewQuery` lets a replacement opening read publish the cached first page. The SQL board query allows the initial cached response to land unless a newer result is already shown.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-database/queries/view-rows.test.ts` and `apps/web/src/lib/queries/database-sql/create-database-sql-query.test.ts` cover opening-read races.

## Prior art

- [#7994](https://github.com/macro-inc/macro/pull/7994): addressed database refresh races on opening.
