---
pr: 7800
title: "fix(crm): align mobile navigation and pipeline layout"
date: 2026-10-08
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/crm-mobile-tabs.tsx"
  - "apps/web/src/features/crm/context/pipelines.ts"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/views/companies.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/pipeline.test.tsx"
  - "apps/web/src/features/crm/views/pipeline.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(crm): align mobile navigation and pipeline layout

[#7800](https://github.com/macro-inc/macro/pull/7800), merged 2026-10-08.

## Symptom

CRM mobile navigation and pipeline tables did not fit the mobile shell consistently.

## Root cause

The CRM views used separate header and inset table layouts without sizing for the measured dock and top safe area.

## Fix

`crm-mobile-tabs.tsx` uses the shared scrollable tabs for CRM records and pipelines. The pipeline adapter provides mobile actions and lets the table fill the available width while reserving space for the dock.

## How it was found

_not recorded_

## Prevention

The CRM patch adds mobile navigation and mobile versus desktop header regressions and updates the CRM browser guide.

## Prior art

None found.
