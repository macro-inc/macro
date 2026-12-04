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
source: backfilled
---

# fix(filters): cap active filter chip label width

[#2993](https://github.com/macro-inc/macro/pull/2993), merged 2026-04-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Caps the active filter chip label at 30 chars with an ellipsis (matching `DisplayName`), exposes the full label via `title`, and pulls the truncation into a shared `truncateLabel` util in `@core/util/string`. Also dedupes the chip label, trigger, wrapper, and remove button into small helpers.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
