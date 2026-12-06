---
pr: 8223
title: "fix(crm): open a shared pipeline link while Customers is open"
date: 2026-10-18
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/route-views.test.tsx"
  - "apps/web/src/features/crm/route-views.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): open a shared pipeline link while Customers is open

[#8223](https://github.com/macro-inc/macro/pull/8223), merged 2026-10-18.

## Symptom

Following a shared pipeline link while Customers was already open could leave the split on the Companies list.

## Root cause

`CompaniesRouteView` read `crmView` only on mount. A query-only navigation left the existing split mounted.

## Fix

`crm-route.ts` parses the pipeline ID from the query. `route-views.tsx` observes location changes and opens that pipeline without requiring a remount.

## How it was found

A user reported that a copied pipeline link did not open the pipeline.

## Prevention

`crm/route-views.test.tsx` covers following a pipeline link in an already mounted view.

## Prior art

- [#8077](https://github.com/macro-inc/macro/pull/8077): Made the initial Customers tab honor `crmView` on a full page load.
