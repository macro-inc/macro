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
source: backfilled
---

# fix(databases): show cached rows when a refresh races the opening read

[#9756](https://github.com/macro-inc/macro/pull/9756), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Opening a database showed its loading skeleton every time, even when its rows were already in the local cache. Each grid's live subscription catches up as it mounts by refreshing the rows, and that network-only refresh replaced the opening cache-and-network read before the cached page could publish. The view then waited on the network on every open. A live change ping that arrives during the open races the same way.

## Fix

- `createDatabaseViewQuery` (table views): a read that replaces the opening one before anything is on screen still shows the cached first page while it revalidates. The network answer then reconciles into the shown rows, which keep their identity.
- `createDatabaseSqlQuery` (boards): a later refresh no longer cancels the opening cache read. That read's answer still shows unless a newer answer is already on screen.
- A refresh that replaces a read still in flight now sends its own request. Before, it joined the older read's urql operation (same key) and could land with the pre-change rows, so a live change arriving mid-read was missed. Page reads and the engine's row source now race their urql query against the run's abort signal.

On a local stack with a 100k-row database and the GraphQL cache on, a warm reopen showed the skeleton for about 500 ms before the change. After it, the skeleton showed for about 265 ms: the cache read plus the render. Before the change, the delay was the full network round trip, which is longer in production. The network answer that follows changes no DOM (same grid and cell nodes). A cold open still goes straight from skeleton to rows. Edits from a second tab still arrive live (under 1 s).

Product call: the skeleton stays for the short time the cache read takes. Hiding it with a delay would add a blank frame to cold opens.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/queries/view-rows.test.ts`
- `apps/web/src/lib/queries/database-sql/create-database-sql-query.test.ts`

## Prior art

_not recorded_
