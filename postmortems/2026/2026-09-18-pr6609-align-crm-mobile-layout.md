---
pr: 6609
title: "fix(web): align CRM mobile layout"
date: 2026-09-18
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/features/companies/views/CrmWorkspace.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-tabs.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(web): align CRM mobile layout

[#6609](https://github.com/macro-inc/macro/pull/6609), merged 2026-09-18.

## Symptom

The mobile Customers workspace did not match the full-frame layout used by other mobile lists.

## Root cause

The CRM route always declared the composable split layout, and its header used desktop workspace controls.

## Fix

`componentRegistry.tsx` selects the legacy split layout on touch devices. `CrmWorkspace.tsx`, `soup-view.tsx`, and `soup-view-tabs.tsx` integrate CRM navigation and filters into the mobile list header.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
