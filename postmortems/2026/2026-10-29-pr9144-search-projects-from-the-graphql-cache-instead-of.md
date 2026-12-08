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
source: enriched
---

# fix(command): search projects from the GraphQL cache instead of per query

[#9144](https://github.com/macro-inc/macro/pull/9144), merged 2026-10-29.

## Symptom

Task project rows disappeared and reappeared while typing in Command-K, moving the highlighted item.

## Root cause

The project source issued a new server request per committed query and disabled previous data, so it emptied on each pending response.

## Fix

Index task projects in the GraphQL Quick Access projection and backfill that entity type. Use the cached project bucket for Command-K, mobile name search, and mentions.

## How it was found

A recording showed repeated row drops as typed queries changed.

## Prevention

`apps/web/src/features/command/mobile/MobileSearchResults.test.tsx` and the cache projection tests cover projects in cached search.

## Prior art

- [#9029](https://github.com/macro-inc/macro/pull/9029): It addressed matching entity rows disappearing in the command menu.
