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
source: backfilled
---

# fix(tags): commit option selections through GraphQL Soup

[#5493](https://github.com/macro-inc/macro/pull/5493), merged 2026-08-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The tag picker's optimism and invalidation both target the normy Soup cache, which the GraphQL transport never populates — so with `enable-graphql-soup` on, a tag applied from a row only appeared after a full page reload. This adds `updateEntityPropertyOptions` to the graph, keeping the add/remove delta semantics so concurrent edits to the same property still compose, and routes the picker through it with a normalized-cache write.

A set's first tag has no property record to patch until the server answers (and `properties` is a link list a bare record write does not extend), so that case rides the in-flight mutation overlay plus a post-commit revalidation of the cached list variants that hold the entity — discovered through id-only membership documents, since a full-item selection misses any variant where some selected field was never written.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/tags/tag-sets-context.test.tsx`
- `apps/web/src/lib/queries/properties/entity.test.tsx`
- `apps/web/src/lib/queries/properties/graphql/entity-options.test.ts`

## Prior art

_not recorded_
