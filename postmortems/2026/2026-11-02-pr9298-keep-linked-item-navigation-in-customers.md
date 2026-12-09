---
pr: 9298
title: "fix(crm): keep linked item navigation in customers"
date: 2026-11-02
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/activity-tasks-adapter.tsx"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/record-tasks-adapter.test.tsx"
  - "apps/web/src/features/crm/record-tasks-adapter.tsx"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/route-views.test.tsx"
  - "apps/web/src/features/crm/route-views.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/item-detail.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/features/crm/views/record-item-list.tsx"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "apps/web/src/routes/app-router-view.tsx"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(crm): keep linked item navigation in customers

[#9298](https://github.com/macro-inc/macro/pull/9298), merged 2026-11-02.

## Symptom

Opening a linked item from CRM activity or a record section left Customers and lost its navigation context.

## Root cause

Linked item navigation targeted standalone details instead of the originating CRM route.

## Fix

Add contextual entity detail routes in `crm-route.ts` and centralize target selection and return state. Keep record and workspace breadcrumbs and history when opening linked items.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/crm-route.test.ts` and `record-tasks-adapter.test.tsx` cover contextual routing.

## Prior art

- [#8344](https://github.com/macro-inc/macro/pull/8344): It introduced contextual URLs for CRM records and pipelines.
