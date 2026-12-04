---
pr: 1809
title: "fix(soup): filter and sort bugs"
date: 2026-03-06
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/filters.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/sort-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-context-filters.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-context-sort.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/sort-options.tsx"
severity: user-facing
source: enriched
---

# fix(soup): filter and sort bugs

[#1809](https://github.com/macro-inc/macro/pull/1809), merged 2026-03-06.

## Symptom

Soup's attachment filter matched emails that only carried calendar invites. Some views also offered an inapplicable frecency sort and a channel visibility filter when public channels were unavailable.

## Root cause

The attachment predicate in `js/app/packages/app/component/next-soup/filters/filters.ts` counted every attachment. The sort dropdown accepted a default options list.

## Fix

Exclude `application/ics` from the attachment count. Require each caller to supply sort options in `sort-dropdown.tsx` and remove the channel visibility filter.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
