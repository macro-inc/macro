---
pr: 9449
title: "fix(tasks): reuse cached project identities without resetting scroll"
date: 2026-11-03
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/entity/README.md"
  - "apps/web/src/features/entity/components/ProjectBreadCrumb.test.ts"
  - "apps/web/src/features/entity/components/ProjectBreadCrumb.tsx"
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/queries/project-identity.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(tasks): reuse cached project identities without resetting scroll

[#9449](https://github.com/macro-inc/macro/pull/9449), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Virtualized list rows requested project identities again on remount, even when the shared normalized cache already held the required fields. Cold folder previews also read pending query data outside their local loading boundary, allowing the parent list to suspend and lose its scroll position.

## Fix

- Read project identities cache-first and resolve their normalized records by ID, including records loaded by project lists or details.
- Preserve network reads for cache misses, detail loading, and explicit permission revalidation.
- Keep folder preview loading within the row without suspending the list, preserving the loading placeholder and navigation guards.
- Add regression coverage for identity reuse, pending metadata, and scroll retention.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/components/ProjectBreadCrumb.test.ts`
- `apps/web/src/features/projects/projects.test.tsx`

## Prior art

_not recorded_
