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
source: backfilled
---

# fix(crm): align mobile navigation and pipeline layout

[#7800](https://github.com/macro-inc/macro/pull/7800), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

CRM now uses the same scrollable mobile navigation tabs as Tasks. Pipeline tables fill the mobile width and stay clear of the top safe area and bottom dock.

## How it was found

_not recorded_

## Prevention

- 88 CRM and shared mobile-tab tests passed, including permission gates, rename failures/retry, and trash confirmation.
- `bun run type-check` and `CHECK_BASE=HEAD just check` passed.
- Verified tab taps and horizontal swipes in the browser, plus edge-to-edge pipeline tables with simulated 44px top and 34px bottom safe areas. Verified opening and dismissing mobile actions, sharing, and trash confirmation without changing hosted data.

## Prior art

_not recorded_
