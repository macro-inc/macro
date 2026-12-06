---
pr: 4116
title: "fix(multi-inbox): unchecking the last inbox selects all instead of none"
date: 2026-06-16
area: "multi-inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/inbox-selector.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search/search-facets.tsx"
severity: user-facing
source: enriched
---

# fix(multi-inbox): unchecking the last inbox selects all instead of none

[#4116](https://github.com/macro-inc/macro/pull/4116), merged 2026-06-16.

## Symptom

Deselecting the last mailbox left the email view or search showing “No inboxes.”

## Root cause

The desktop selector, mobile drawer, and search facet forwarded an empty array to the inbox picker as an explicit selection.

## Fix

Call `reset` for empty selections in `inbox-selector.tsx`, `mobile-filter-drawer.tsx`, and `search/search-facets.tsx`. Keep the normal change handler for nonempty selections.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
