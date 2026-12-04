---
pr: 3419
title: "fix(soup): group by query bugs"
date: 2026-05-20
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/expanded/dynamic.rs"
  - "rust/cloud-storage/soup/src/outbound/pg_soup_repo/grouping.rs"
severity: user-facing
source: enriched
---

# fix(soup): group by query bugs

[#3419](https://github.com/macro-inc/macro/pull/3419), merged 2026-05-20.

## Symptom

Grouped Soup results could omit entire groups.

## Root cause

`build_grouped_query` in `dynamic.rs` applied one global limit after it formed the groups. Property grouping in `grouping.rs` also assumed values were arrays of select option IDs.

## Fix

The SQL applies the final limit only when fetching more rows within one group. Property grouping chooses a value expression based on the property type, and the client removes its inflated group-fetch limit workaround.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
