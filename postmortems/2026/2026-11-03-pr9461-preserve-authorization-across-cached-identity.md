---
pr: 9461
title: "fix(projects): preserve authorization across cached identity reads"
date: 2026-11-03
area: "projects"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/queries/project-identity.ts"
  - "apps/web/src/lib/graphql-cache/exchange/network-revalidation-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/network-revalidation-exchange.ts"
  - "apps/web/src/lib/queries/authorization.test.ts"
  - "apps/web/src/lib/queries/authorization.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(projects): preserve authorization across cached identity reads

[#9461](https://github.com/macro-inc/macro/pull/9461), merged 2026-11-03.

## Symptom

A cache-first project identity could reappear on remount after authorization had been denied. Cached identity data for a different viewer could remain hidden without a fresh request.

## Root cause

Project identity queries relied on mount-local denial state, and authorization results were not tied to the denial version current when the request started.

## Fix

`project-identity.ts` shares denial state by client, operation, viewer, and project. `authorization.ts` and the revalidation exchange track request versions and initiate a fresh authorization for a rejected previous-viewer cache hit.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/projects/projects.test.tsx`, `apps/web/src/lib/queries/authorization.test.ts`, and `apps/web/src/lib/graphql-cache/exchange/network-revalidation-exchange.test.ts` cover remounts, viewer changes, and stale or revalidation responses.

## Prior art

- [#9449](https://github.com/macro-inc/macro/pull/9449): Earlier adoption of cached project identities in task lists.
