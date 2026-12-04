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
source: enriched
---

# fix(tasks): unlink both dates in one step and show the range in the pill's card

[#11962](https://github.com/macro-inc/macro/pull/11962), merged 2026-11-23.

## Symptom

Unlinking a task's date range briefly showed the due date alone and reflowed the row twice. Its hover card also described only the due date.

## Root cause

`InlineTaskProperties` awaited two separate property saves, and `PropertyTooltip` did not receive the pill's formatted range text.

## Fix

The task property UI clears both dates optimistically and sends one bulk save, with both dates restored together on failure. `PropertyTooltip` uses the pill's `valueText` for its date description.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx` and `apps/web/src/features/property/component/propertyValue/PropertyTooltip.test.tsx` cover unlinking and date text.

## Prior art

- [#8845](https://github.com/macro-inc/macro/pull/8845): Addressed consistency between a property pill action and its hover card.
- [#9644](https://github.com/macro-inc/macro/pull/9644): Unified task property pills and their menus.
