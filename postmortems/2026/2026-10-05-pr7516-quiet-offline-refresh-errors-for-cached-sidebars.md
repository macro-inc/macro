---
pr: 7516
title: "fix(web): quiet offline refresh errors for cached sidebars"
date: 2026-10-05
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/queries/project-soup.test.ts"
  - "apps/web/src/features/projects/queries/project-soup.ts"
  - "apps/web/src/features/projects/views/projects-sidebar.test.tsx"
  - "apps/web/src/features/projects/views/projects-sidebar.tsx"
  - "apps/web/src/lib/core/util/request-error.test.ts"
  - "apps/web/src/lib/core/util/request-error.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: enriched
---

# fix(web): quiet offline refresh errors for cached sidebars

[#7516](https://github.com/macro-inc/macro/pull/7516), merged 2026-10-05.

## Symptom

Chat and My projects could show refresh warnings while usable cached rows remained visible offline.

## Root cause

The GraphQL list waited for local reconciliation before counting its cached data as usable. The project source and sidebar surfaced response-free refresh failures despite cache hits.

## Fix

Recognize cached results for the active query and generation in `lib/queries/soup/graphql/items.ts`. Classify response-free errors in `request-error.ts` and suppress them for cached project refreshes while preserving HTTP, GraphQL, and pagination errors.

## How it was found

Browser offline checks reproduced the incorrect cached-sidebar warning and regression cases failed before the fix.

## Prevention

Add tests in `items.test.ts`, `request-error.test.ts`, `project-soup.test.ts`, and `projects-sidebar.test.tsx`.

## Prior art

- [#7499](https://github.com/macro-inc/macro/pull/7499): Earlier change to retain usable cached data on refresh failures.
