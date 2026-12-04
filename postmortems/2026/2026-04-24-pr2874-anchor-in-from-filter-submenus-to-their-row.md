---
pr: 2874
title: "fix(search): anchor In/From filter submenus to their row"
date: 2026-04-24
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(search): anchor In/From filter submenus to their row

[#2874](https://github.com/macro-inc/macro/pull/2874), merged 2026-04-24.

## Symptom

Nested In and From search filters opened at the viewport corner and were skipped by arrow-key navigation.

## Root cause

Nested menu JSX was evaluated in the outer dropdown content's context, so the menu library registered it under the wrong parent.

## Fix

Use `Switch` and `Match` in `unified-filter-dropdown.tsx` to instantiate nested submenus within their row's `SubContent`. Share the row label between flat and nested items.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2643](https://github.com/macro-inc/macro/pull/2643): It addressed keyboard navigation for these nested filter controls.
