---
pr: 1087
title: "fix: channel name in search should appear regardless of order"
date: 2026-01-20
area: "repo"
crates: []
paths:
  - "js/app/packages/core/util/freshSort.test.ts"
  - "js/app/packages/core/util/freshSort.ts"
  - "js/app/packages/core/util/fuzzy.test.ts"
  - "js/app/packages/core/util/fuzzy.ts"
severity: user-facing
source: enriched
---

# fix: channel name in search should appear regardless of order

[#1087](https://github.com/macro-inc/macro/pull/1087), merged 2026-01-20.

## Symptom

Local search could omit channels when users entered space-separated name terms in a different order.

## Root cause

`createFreshSearch` in `core/util/freshSort.ts` only enabled special channel matching for comma-delimited queries, and `fuzzyMatch` treated the query as a single string.

## Fix

Match comma- or space-delimited channel terms independently in `core/util/fuzzy.ts` and use the new scorer in `createFreshSearch`. Use the same term splitting for highlights in local list search.

## How it was found

_not recorded_

## Prevention

`freshSort.test.ts` adds out-of-order, space-delimited channel search cases. `fuzzy.test.ts` covers delimiter matching, order independence, and missing terms.

## Prior art

None found.
