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
source: enriched
---

# fix(properties): read an entity's properties from the primary

[#8091](https://github.com/macro-inc/macro/pull/8091), merged 2026-10-19.

## Symptom

A newly created task could show only the Project placeholder and omit saved properties until the read replica caught up.

## Root cause

The properties panel fetched a single entity through the replica-backed Soup feed, which could lag the primary writes.

## Fix

The properties query uses the exact-entity GraphQL `soupEntity` field backed by the primary. The page can read committed properties immediately after creation or editing.

## How it was found

A development report coincided with a replica replay stall that left recent task data missing from its reads.

## Prevention

`apps/web/src/lib/queries/properties/graphql/entity-options.test.ts` and `entity.test.ts` cover the exact-entity query, and the task property optimism browser fixture exercises the visible update.

## Prior art

- [#7962](https://github.com/macro-inc/macro/pull/7962): moved realtime entity hydration to primary reads for the same consistency issue.
