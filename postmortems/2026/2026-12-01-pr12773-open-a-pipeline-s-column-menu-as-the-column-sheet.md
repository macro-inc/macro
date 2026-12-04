---
pr: 12773
title: "fix(crm): open a pipeline's column menu as the column sheet on phones"
date: 2026-12-01
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/pipeline-adapter.test.tsx"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
severity: user-facing
source: enriched
---

# fix(crm): open a pipeline's column menu as the column sheet on phones

[#12773](https://github.com/macro-inc/macro/pull/12773), merged 2026-12-01.

## Symptom

The mobile pipeline column dropdown could place its Change type submenu outside the screen.

## Root cause

The CRM pipeline did not mount the records context that selects the database column sheet on touch.

## Fix

Wrap pipeline records in `DatabasePageRecords`. The touch path can open `ColumnMenuDrawer` with Change type inside the sheet.

## How it was found

_not recorded_

## Prevention

Cover the pipeline wiring in `apps/web/src/features/crm/pipeline-adapter.test.tsx`.

## Prior art

None found.
