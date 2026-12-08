---
pr: 2637
title: "fix(search): keep In/From chip popup open on multi-select"
date: 2026-04-16
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/active-filter-chips.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-filter-controls.tsx"
  - "js/app/packages/entity/src/extractors/entity-icon.tsx"
severity: user-facing
source: enriched
---

# fix(search): keep In/From chip popup open on multi-select

[#2637](https://github.com/macro-inc/macro/pull/2637), merged 2026-04-16.

## Symptom

Selecting a channel or sender in a search chip closed the popup during multi-select. Channel icons in the picker could also react to clicks and hover.

## Root cause

Filter updates created new objects and remounted the chips, discarding their open state. Picker entries rendered interactive entity icons by default.

## Fix

The chips persist open and search state across remounts and use toggle selection with `closeOnSelection={false}`. The channel picker passes click and tooltip suppression through `EntityIconWithAvatar`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
