---
pr: 8077
title: "fix(crm): sync Customers tab state with URL search and history"
date: 2026-10-15
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/crm.tsx"
  - "apps/web/src/features/crm/route-views.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/default-view.tsx"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(crm): sync Customers tab state with URL search and history

[#8077](https://github.com/macro-inc/macro/pull/8077), merged 2026-10-15.

## Symptom

Browser Back and Forward could fail to restore the selected Customers tab.

## Root cause

CRM pane search tracked pipeline requests but did not encode the current tab for general history navigation.

## Fix

Add `tab` to the CRM split search schema and push user tab changes into history. Replace history for initial saved defaults, and reconcile restored tabs with the view's selection and filters.

## How it was found

_not recorded_

## Prevention

Add pane tab encoding cases in `crm-route.test.ts` and history reconciliation coverage in `views/crm-workspace.test.tsx`.

## Prior art

None found.
