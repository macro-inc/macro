---
pr: 8344
title: "fix(crm): give opened records and pipelines their own URLs"
date: 2026-10-20
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/features/block-pipeline/component/PipelineBlock.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/core/record.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/crm-hosted-content.ts"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/crm.tsx"
  - "apps/web/src/features/crm/navigation-adapter.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/route-views.test.tsx"
  - "apps/web/src/features/crm/route-views.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "apps/web/src/routes/app-router-view.tsx"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(crm): give opened records and pipelines their own URLs

[#8344](https://github.com/macro-inc/macro/pull/8344), merged 2026-10-20.

## Symptom

Opening a company or contact in Customers left the URL unchanged. Back left the workspace, and Forward or reload could not restore the selected record.

## Root cause

The CRM workspace stored the selected record in local state and encoded pipelines as list tabs or special query parameters.

## Fix

Give records and pipelines child routes in `features/crm/crm-route.ts`, keeping list tabs in their search namespace. Push detail navigation into history and redirect legacy pipeline links in `app-middleware.ts`.

## How it was found

_not recorded_

## Prevention

Add route and adapter coverage in `features/crm/crm-route.test.ts` and `route-adapter.test.tsx`, and update workspace and detail route tests.

## Prior art

- [#8077](https://github.com/macro-inc/macro/pull/8077): Moved Customers list tabs into URL state and history.
- [#8223](https://github.com/macro-inc/macro/pull/8223): Handled opening shared pipelines in the existing Customers view.
