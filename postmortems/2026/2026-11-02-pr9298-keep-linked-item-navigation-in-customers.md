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
source: backfilled
---

# fix(crm): keep linked item navigation in customers

[#9298](https://github.com/macro-inc/macro/pull/9298), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Opening an item from a CRM activity view or record section left the
Customers workspace and lost its navigation context.

## Fix

- Add contextual entity-type routes under CRM views, records, and pipelines
  without an intermediate `/item/` path segment.
- Append only the item ID in Tasks, Emails, Calls, and Databases record
  sections; infer the renderer from the section and omit task suffixes.
- Reject redundant typed record URLs instead of retaining fallback routes.
- Keep type metadata for workspace activity and record Files/overview notes.
- Centralize item route selection and state lookup; restore source history
  through merged route parameters instead of repeated route-ID checks.
- Open linked tasks, email, notes, calls, and databases inside Customers.
- Preserve source breadcrumbs, record names, history, and list return state.
- Omit record-section labels and redundant preview-title separators.
- Reuse authorized viewers, document menus, and sharing controls.
- Retain modified-click navigation and standalone record previews.
- Cover navigation, direct links, mobile redirects, and history regressions.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/crm-route.test.ts`
- `apps/web/src/features/crm/record-tasks-adapter.test.tsx`
- `apps/web/src/features/crm/route-adapter.test.tsx`
- `apps/web/src/features/crm/route-views.test.tsx`
- `apps/web/src/features/crm/views/crm-workspace.test.tsx`

## Prior art

_not recorded_
