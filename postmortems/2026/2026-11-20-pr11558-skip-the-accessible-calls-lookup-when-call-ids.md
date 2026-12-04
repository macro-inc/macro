---
pr: 11558
title: "fix(search): skip the accessible-calls lookup when call_ids excludes calls"
date: 2026-11-20
area: "search"
crates:
  - "models_search"
  - "web"
paths:
  - "apps/web/src/features/crm/queries/company-search.test.ts"
  - "apps/web/src/features/crm/queries/company-search.ts"
  - "crates/models_search/src/unified.rs"
  - "crates/models_search/src/unified/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): skip the accessible-calls lookup when call_ids excludes calls

[#11558](https://github.com/macro-inc/macro/pull/11558), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The web app's shared search filters (`QUERY_FILTERS_BASE`) exclude calls by putting the nil id in `call_filters.call_ids`, but unified search only treated a nil `call_filters.channel_ids` as excluding calls (`SearchEntityFilters::from`). Every request built on those filters still ran the accessible-calls lookup (`filter_calls` → `get_accessible_call_ids`), then intersected the result with the nil id and got nothing, so the work changed no result.

Production before (indexed spans, last 7 days, `perform_unified_search` on cloud-storage-service): the accessible-calls lookup ran in 23,924 of 26,369 unified searches (91%), at p50 15 ms, p95 62 ms and p99 531 ms. Unified search overall was p50 689 ms, p95 8.2 s. The query review of #11550 found it; that PR worked around it for the Companies picker by also sending a nil `channel_ids`.

## Fix

- `models_search/src/unified.rs`: a nil id in `call_filters.call_ids` now excludes calls, like a nil `channel_ids`, and is stripped like the other nil markers. The accessible-calls lookup is skipped for those requests; results are unchanged, since the lookup's output was intersected with the nil id before.
- `crm/queries/company-search.ts`: drops #11550's extra `channel_ids` marker, now redundant; the request keeps the shared base filters' nil `call_ids`.
- Tests: `nil_call_ids_exclude_call_records` (fails on main) covers a nil `call_ids`, a nil `channel_ids`, a real call id and no filter; the company search request test now checks the base filters' nil `call_ids`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/queries/company-search.test.ts`

## Prior art

_not recorded_
