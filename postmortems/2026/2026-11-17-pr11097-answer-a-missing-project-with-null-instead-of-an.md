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
source: backfilled
---

# fix(projects): answer a missing project with null instead of an omitted field

[#11097](https://github.com/macro-inc/macro/pull/11097), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

When a resolver errors, async-graphql 7.2 (the workspace's version) does not apply GraphQL null propagation. It leaves the errored field out of its parent and reports the error beside it (upstream issue async-graphql/async-graphql#1801; the revert ships only in the 8.0 release candidates). `GraphqlUser.initiative` is non-null and answers a deleted or hidden project with `NOT_FOUND`, so the web received `{ user: { id } }`, and code typed against the schema read a property off `undefined`. That crashed the channel view and the project page until #10742 guarded the project read.

Every other single-entity read (`soupEntity`, `emailThread`, `agentSession`, `savedView`) already answers a missing or hidden entity with `null`; `initiative` was the only one that errored.

Changing the library version would not fix this. The stable 7.0 releases before the regression, and the 8.0 release candidates, null the whole `data` for any resolver error under the non-null `user`, including the own error of a nullable field. One inbox whose send-as aliases fail to load would then blank every inbox in the mail account list.

## Fix

`GraphqlUser.visibleInitiative(initiativeId)` returns `null` for a missing or hidden project, and the web project reads use it. Null reaches the existing states: "Project unavailable" on the project page and "Unavailable project" on attachments.

The normalized cache stores that null, and a stored null outranks the project's record when the record arrives later (`FieldSource::Entity` in `crates/client/cache-core/src/denormalize.rs`). The project identity read is `cache-first`, so without more work a project shared with the viewer again would stay unavailable. So a cached null is shown only after the server has confirmed it during the read:

```
cached null ──► pending ──► one network-only read ──► project ──► shown
                                                  ├─► null    ──► unavailable
                                                  └─► failed  ──► unavailable (offline)
```

For a project that is really gone, this costs the one request it already costs today: an errored result is never cached, so every open of a missing project asked the server.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/projects.test.tsx`
- `apps/web/src/features/projects/queries/create-project.test.ts`
- `apps/web/src/features/projects/queries/project-soup.test.ts`
- `apps/web/src/lib/service-clients/service-storage/initiative.test.ts`
- `crates/client/cache-core/tests/initiative.rs`
- `crates/complete_graph/src/sdl_test.rs`

## Prior art

_not recorded_
