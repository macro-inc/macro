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
source: backfilled
---

# fix: show parent project breadcrumb for folders too

[#607](https://github.com/macro-inc/macro/pull/607), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

also standardizes projectId for entity data so we don't need to special case on parentid for type === 'project'

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
