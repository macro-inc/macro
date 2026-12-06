---
pr: 4465
title: "fix(inbox): ui and filter improvements"
date: 2026-07-07
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/next-soup/filters/configs/general.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/compile.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/types.ts"
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/group-by-date.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/InboxCard.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/InboxListEntity.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/inbox-expansion.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/utils.ts"
  - "js/app/packages/entity/src/components/MultiSelectCheckbox.tsx"
severity: user-facing
source: enriched
---

# fix(inbox): ui and filter improvements

[#4465](https://github.com/macro-inc/macro/pull/4465), merged 2026-07-07.

## Symptom

Inbox filters could omit channel-thread state when applying read or done criteria.

## Root cause

The Soup filter definitions and sidebar presets supplied state for other item types without setting the corresponding channel-thread fields.

## Fix

`filters/configs/general.ts` adds seen and done criteria for channel threads. `soup-filter-presets.ts` also excludes done threads from inbox presets and adds date grouping to affected tabs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
