---
pr: 6921
title: "fix(drive): restore breadcrumb trails from history"
date: 2026-09-24
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/tests/activity-registration.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/entity-detail/EntityDetailBreadcrumbItem.tsx"
  - "apps/web/src/features/drive-view/drive-detail-navigation.tsx"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/drive-view/primitives/drive-detail-trail.ts"
  - "apps/web/src/features/drive-view/primitives/drive-route.ts"
  - "apps/web/src/features/drive-view/route.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(drive): restore breadcrumb trails from history

[#6921](https://github.com/macro-inc/macro/pull/6921), merged 2026-09-24.

## Symptom

Drive detail navigation could show stale or inappropriate breadcrumb trails after using history or opening items from lists and favorites.

## Root cause

_not recorded_

## Fix

Start from a fresh trail for list and favorite selections while preserving nested detail navigation. Use canonical document routes and resolve current breadcrumb labels with `useItemRawName` in `EntityDetailBreadcrumbItem.tsx`.

## How it was found

_not recorded_

## Prevention

Update split history test fixtures in `components/app/split-layout/tests/activity-registration.test.tsx` and `layoutManager.test.ts`.

## Prior art

None found.
