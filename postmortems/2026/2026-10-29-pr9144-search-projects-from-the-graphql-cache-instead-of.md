---
pr: 9144
title: "fix(command): search projects from the GraphQL cache instead of per query"
date: 2026-10-29
area: "command"
crates:
  - "cache-core"
  - "client"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/command/CommandItem.tsx"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/open-command-result.ts"
  - "apps/web/src/features/command/project-items.test.tsx"
  - "apps/web/src/features/command/project-items.ts"
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "apps/web/src/features/command/rank-command-search-items.test.ts"
  - "apps/web/src/features/command/rank-command-search-items.ts"
  - "apps/web/src/features/command/useCommandItems.contacts.test.ts"
  - "apps/web/src/features/command/useCommandItems.test.ts"
  - "apps/web/src/features/command/useCommandItems.test.tsx"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "apps/web/src/features/projects/project-search.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.ts"
  - "apps/web/src/lib/queries/soup/backfill.test.tsx"
  - "apps/web/src/lib/queries/soup/backfill.ts"
  - "apps/web/src/lib/queries/soup/graphql/initiatives.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/initiatives.graphql"
  - "crates/client/cache-core/AGENTS.md"
  - "crates/client/cache-core/src/search.rs"
  - "crates/client/cache-core/src/search/test.rs"
  - "crates/client/cache-core/tests/initiative.rs"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(command): search projects from the GraphQL cache instead of per query

[#9144](https://github.com/macro-inc/macro/pull/9144), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Typing in Cmd+K made task projects blink out and back on every query change.
Cmd+K's project rows came from their own server Soup search per committed query
(`useProjectCommandItems`), and the shared project source runs with
`keepPreviousData: false`, so the rows were empty until each response arrived.
The rows below jumped up and the highlighted row moved. A recording showed 5
drops in 5 seconds, one to three frames each.

Projects were the one Cmd+K row type that bypassed the GraphQL cache. The cache's
Quick Access search index covered documents, chats, Drive folders, emails,
channels, CRM records and users, but not `GraphqlSoupInitiative`. Soup also
returns initiatives only when a filter opts in, and no backfill lane did, so
project records reached the cache only after the Projects view loaded them. The
@ menu got projects from a third source, a REST feed of up to 500.

## Fix

Projects become an ordinary cached Quick Access entity:

```
Soup backfill "initiatives" lane --> normalized GraphQL cache --> Quick Access projection (bucket "initiative")
initiative mutations ---------------^                                   |
                                         Cmd+K, mobile name search, @ menu, entity pickers
```

The cache indexes `GraphqlSoupInitiative` by display name, with viewed-first
recency read from its embedded `metadata`. Quick Access sends the `initiative`
bucket to the cache search and reads hits by key, and Cmd+K takes its projects
from that bucket. Typing never waits on a request, so rows stay in place.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchResults.test.tsx`
- `apps/web/src/features/command/project-items.test.tsx`
- `apps/web/src/features/command/rank-command-search-items.test.ts`
- `apps/web/src/features/command/useCommandItems.contacts.test.ts`
- `apps/web/src/features/command/useCommandItems.test.ts`
- `apps/web/src/features/command/useCommandItems.test.tsx`
- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/queries/soup/backfill.test.tsx`
- `crates/client/cache-core/tests/initiative.rs`

## Prior art

_not recorded_
