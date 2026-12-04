---
pr: 11962
title: "fix(tasks): unlink both dates in one step and show the range in the pill's card"
date: 2026-11-23
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskProperties.tsx"
  - "apps/web/src/features/property/component/PropertyValuePill.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyTooltip.test.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyTooltip.tsx"
  - "apps/web/src/features/property/extractors/PropertyTooltip.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): unlink both dates in one step and show the range in the pill's card

[#11962](https://github.com/macro-inc/macro/pull/11962), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Unlink in the hover card of a task's dates pill cleared the start date and then the due date as two saves, awaiting the first before sending the second. In between, the pill showed the due date alone, and the row reflowed twice. Now both dates read as cleared from the click and go out as one bulk save, so the pill steps from the range straight to empty with one layout change. If the save fails, the mark lifts as the cache rolls the optimistic writes back, and both dates return together.

The hover card of a range pill also named only the due date (`Due Date Nov 24, 2026`). The card now reads the text the pill shows: the range, or `Nov 23 →` for a start alone, which before read "No Due Date set". `PropertyTooltip` takes the pill's `valueText` for date values; nothing else passes it, so other cards are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx`
- `apps/web/src/features/property/component/propertyValue/PropertyTooltip.test.tsx`

## Prior art

_not recorded_
