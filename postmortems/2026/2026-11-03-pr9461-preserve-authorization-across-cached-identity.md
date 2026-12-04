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
source: backfilled
---

# fix(projects): preserve authorization across cached identity reads

[#9461](https://github.com/macro-inc/macro/pull/9461), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

A cache-first project identity could reappear after an authorization denial when its row remounted. Cached data for another viewer was hidden but did not trigger immediate recovery.

## Fix

Project reads share denial state for the client lifetime, keyed by operation, viewer, and project. Each dispatched request captures the current denial version so older responses cannot clear newer denials. Other authorization consumers retain their existing mount-local behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/projects.test.tsx`
- `apps/web/src/lib/graphql-cache/exchange/network-revalidation-exchange.test.ts`
- `apps/web/src/lib/queries/authorization.test.ts`

## Prior art

_not recorded_
