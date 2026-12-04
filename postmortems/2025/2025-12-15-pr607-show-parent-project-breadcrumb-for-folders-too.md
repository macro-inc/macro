---
pr: 607
title: "fix: show parent project breadcrumb for folders too"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
  - "js/app/packages/macro-entity/src/queries/dss.ts"
  - "js/app/packages/macro-entity/src/queries/project.ts"
  - "js/app/packages/macro-entity/src/queries/search.ts"
  - "js/app/packages/macro-entity/src/types/entity.ts"
severity: user-facing
source: enriched
---

# fix: show parent project breadcrumb for folders too

[#607](https://github.com/macro-inc/macro/pull/607), merged 2025-12-15.

## Symptom

Folder rows could omit their parent project breadcrumb.

## Root cause

The containment check in `queries/project.ts` only accepted chat and document entities, while folder data represented its containing project as `parentId`.

## Fix

Map the parent project to `projectId` for folder entities from DSS and search. Use `getEntityProjectId` for containment and pass the ID into `createProjectQuery`, which runs only when authentication and an ID are available.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
