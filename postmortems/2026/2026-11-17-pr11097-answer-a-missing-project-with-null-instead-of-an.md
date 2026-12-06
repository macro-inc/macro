---
pr: 11097
title: "fix(projects): answer a missing project with null instead of an omitted field"
date: 2026-11-17
area: "projects"
crates:
  - "cache-core"
  - "client"
  - "complete_graph"
  - "graphql_initiative"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/queries/create-project.test.ts"
  - "apps/web/src/features/projects/queries/project-identity.ts"
  - "apps/web/src/features/projects/queries/project-soup.test.ts"
  - "apps/web/src/features/projects/queries/project-soup.ts"
  - "apps/web/src/lib/graphql-cache/generated/entity-resolver-schema.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/initiatives.graphql"
  - "apps/web/src/lib/service-clients/service-storage/initiative.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/initiative.ts"
  - "crates/client/cache-core/tests/initiative.rs"
  - "crates/complete_graph/src/schema.rs"
  - "crates/complete_graph/src/schema/test/initiative.rs"
  - "crates/complete_graph/src/sdl_test.rs"
  - "crates/graphql_initiative/AGENTS.md"
  - "crates/graphql_initiative/src/lib.rs"
  - "crates/graphql_initiative/src/query.rs"
  - "docs/guides/add-graphql-field.md"
  - "static_assets/schema.graphql"
severity: user-facing
source: enriched
---

# fix(projects): answer a missing project with null instead of an omitted field

[#11097](https://github.com/macro-inc/macro/pull/11097), merged 2026-11-17.

## Symptom

A deleted or hidden project could crash its page or the channel view when the frontend read an absent GraphQL field.

## Root cause

The non-null `GraphqlUser.initiative` resolver returned an error for missing projects. The GraphQL runtime omitted the field, leaving callers with undefined.

## Fix

Project identity reads use nullable `visibleInitiative`, which returns null for missing or hidden projects. The client honors that response while revalidating project visibility.

## How it was found

_not recorded_

## Prevention

`crates/complete_graph/src/schema/test/initiative.rs` and `crates/client/cache-core/tests/initiative.rs` cover resolver and cache semantics, and the project query tests cover UI reads.

## Prior art

- [#10742](https://github.com/macro-inc/macro/pull/10742): guarded the frontend against an absent project before the nullable resolver was added.
