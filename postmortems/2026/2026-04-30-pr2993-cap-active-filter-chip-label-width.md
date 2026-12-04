---
pr: 2993
title: "fix(filters): cap active filter chip label width"
date: 2026-04-30
area: "filters"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/core/util/string.ts"
  - "js/app/packages/entity/src/components/DisplayName.tsx"
severity: user-facing
source: enriched
---

# fix(filters): cap active filter chip label width

[#2993](https://github.com/macro-inc/macro/pull/2993), merged 2026-04-30.

## Symptom

A long active filter label could make its chip excessively wide.

## Root cause

`active-filter-chips.tsx` rendered the complete option label into the chip.

## Fix

Use the shared `truncateLabel` helper from `core/util/string.ts` to cap the visible option label at 30 characters and expose the full text through `title`. Share the label, trigger, and removal rendering between chip variants.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
