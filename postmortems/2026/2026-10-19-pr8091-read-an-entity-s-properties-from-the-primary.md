---
pr: 8091
title: "fix(properties): read an entity's properties from the primary"
date: 2026-10-19
area: "properties"
crates:
  - "complete_graph"
  - "document_storage_service"
  - "graphql_soup"
  - "web"
paths:
  - "apps/web/scripts/generate-graphql-cache-entity-resolver-schema.test.ts"
  - "apps/web/scripts/generate-graphql-cache-entity-resolver-schema.ts"
  - "apps/web/src/features/activity/queries/entity-query.ts"
  - "apps/web/src/features/tasks-view/browser-test/property-optimism.tsx"
  - "apps/web/src/lib/graphql-cache/generated/entity-resolver-schema.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity-options.test.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity-options.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity.test.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/entity-properties.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/tests/functional/optimistic-mutations.spec.ts"
  - "apps/web/tests/functional/optimistic-mutations/fixture.tsx"
  - "crates/complete_graph/src/schema.rs"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/complete_graph/src/schema/test/soup_patches.rs"
  - "crates/graphql_soup/src/lib.rs"
  - "crates/graphql_soup/src/loaders.rs"
  - "crates/graphql_soup/src/resolvers.rs"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/server.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: backfilled
---

# fix(properties): read an entity's properties from the primary

[#8091](https://github.com/macro-inc/macro/pull/8091), merged 2026-10-19.

## Symptom

The properties panel loads an entity through `user.soup(input)` filtered to that one entity. That covers the task side panel, the task header pills, the property editor and task previews. Soup reads the read replica. When the replica is behind, a task opened right after it was created is missing from that read, so:

- the panel shows only the Project placeholder;
- every company, contact or status saved to the task stays invisible, even though each save commits to the primary.

Reloading doesn't help until the replica catches up.

This is what the bug report hit. On 2026-10-15, dev's read replica stopped replaying from about 15:46 to 15:56 UTC, peaking at 580 s of lag. Every company and contact the reporter picked in that window was saved (the task's activity log has each one) but never shown. Prod's replica lags 5–28 s during US hours. That's enough to hit this when "Continue editing in split" opens a task immediately after creating it.

## Root cause

_not recorded_

## Fix

Reads of a single entity that must see a write committed moments earlier already go to the primary: `agentSession`, initiative detail, and `soupUpdates` hydration (#7962). This gives an entity's properties the same treatment:

- **New field.** `user.soupEntity(input: { entityType, entityId })` loads one Soup entity through the primary-backed Soup item loader with team access, the same loader `soupUpdates` hydration uses. That loader is renamed from `SoupUpdateHydrationLoader` to `PrimarySoupItemLoader` now that it serves both reads.
- **Query switch.** The `EntityProperties` query and its optimistic-link revalidations use `soupEntity` instead of a one-item `soup` list. The `properties` edge already read the primary; only finding the entity went through the replica.
- **Input builder.** `buildEntityPropertiesInput` now maps a property entity type to `GraphqlSoupEntityType`. The activity query had borrowed it as a Soup-list input; it now uses `buildGraphqlEntitySoupInput` directly.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/generate-graphql-cache-entity-resolver-schema.test.ts`
- `apps/web/src/features/tasks-view/browser-test/property-optimism.tsx`
- `apps/web/src/lib/queries/properties/graphql/entity-options.test.ts`
- `apps/web/src/lib/queries/properties/graphql/entity.test.ts`
- `apps/web/tests/functional/optimistic-mutations.spec.ts`
- `apps/web/tests/functional/optimistic-mutations/fixture.tsx`

## Prior art

_not recorded_
