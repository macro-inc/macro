---
pr: 2847
title: "fix(soup): missing call exclusion query filters"
date: 2026-04-24
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/query-filters.ts"
severity: user-facing
source: enriched
---

# fix(soup): missing call exclusion query filters

[#2847](https://github.com/macro-inc/macro/pull/2847), merged 2026-04-24.

## Symptom

Call entities could appear in list presets that were meant to exclude them.

## Root cause

`QUERY_FILTERS` omitted call exclusions in several preset definitions.

## Fix

`query-filters.ts` adds `call_filters: { channel_ids: EXCLUDE }` to the affected presets. Their queries now request call exclusion explicitly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
