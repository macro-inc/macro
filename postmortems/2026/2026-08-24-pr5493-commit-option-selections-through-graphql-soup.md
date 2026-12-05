---
pr: 5493
title: "fix(tags): commit option selections through GraphQL Soup"
date: 2026-08-24
area: "tags"
crates:
  - "graphql_properties"
  - "web"
paths:
  - "apps/web/src/features/property/tags/EntityRowTags.tsx"
  - "apps/web/src/features/property/tags/tag-sets-context.test.tsx"
  - "apps/web/src/features/property/tags/useDocTags.ts"
  - "apps/web/src/features/property/tags/useSoupResolvedTags.ts"
  - "apps/web/src/lib/queries/properties/entity.test.tsx"
  - "apps/web/src/lib/queries/properties/entity.ts"
  - "apps/web/src/lib/queries/properties/graphql-optimistic.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity-options.test.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity-options.ts"
  - "apps/web/src/lib/queries/properties/graphql/entity.ts"
  - "apps/web/src/lib/queries/properties/in-flight-options.ts"
  - "apps/web/src/lib/queries/properties/option-deltas.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup-membership.graphql"
  - "apps/web/src/lib/service-clients/service-storage/graphql/update-entity-property-options.graphql"
  - "crates/graphql_properties/src/lib.rs"
  - "crates/graphql_properties/src/mutations.rs"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(tags): commit option selections through GraphQL Soup

[#5493](https://github.com/macro-inc/macro/pull/5493), merged 2026-08-24.

## Symptom

With the GraphQL entity list enabled, a tag selected from a row could remain invisible until a full reload.

## Root cause

The tag picker wrote to and invalidated the REST normalized cache, which GraphQL did not populate. An entity's first tag also lacked a property record to patch before the server responded.

## Fix

The picker uses `updateEntityPropertyOptions` with add and remove deltas and writes to the GraphQL normalized cache. `EntityRowTags.tsx` overlays in-flight options, and the first tag triggers revalidation for cached lists that contain the entity.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4935](https://github.com/macro-inc/macro/pull/4935): Added a tag label menu in the same row-tag workflow.
