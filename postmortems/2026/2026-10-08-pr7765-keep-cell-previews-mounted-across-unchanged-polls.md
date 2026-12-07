---
pr: 7765
title: "fix(databases): keep cell previews mounted across unchanged polls"
date: 2026-10-08
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/queries/pipeline-data.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.preview.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/queries/api-source.ts"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: enriched
---

# fix(databases): keep cell previews mounted across unchanged polls

[#7765](https://github.com/macro-inc/macro/pull/7765), merged 2026-10-08.

## Symptom

Company previews in Pipeline cells remounted and requested data on each five-second poll, even when values were unchanged.

## Root cause

`TextCell` read props directly from recreated row objects, and the schema query replaced column objects during refresh.

## Fix

`grid-cell.tsx` memoizes the cell value, and `api-source.ts` reconciles schema columns by ID. Unchanged data keeps existing previews mounted.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/database/components/grid-cell.preview.test.tsx` covers preview stability, and `apps/web/src/features/crm/queries/pipeline-data.test.tsx` checks column identity across a background refresh.

## Prior art

None found.
