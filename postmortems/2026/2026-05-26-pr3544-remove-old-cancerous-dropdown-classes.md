---
pr: 3544
title: "fix(ui): remove old cancerous dropdown classes"
date: 2026-05-26
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(ui): remove old cancerous dropdown classes

[#3544](https://github.com/macro-inc/macro/pull/3544), merged 2026-05-26.

## Symptom

_not recorded_

## Root cause

`unified-filter-dropdown.tsx` used local minimum widths on several submenus and put the inline search directly in submenu content.

## Fix

Remove the width overrides from the filter submenus. Wrap `SearchableMultiSelectInline` in a `Dropdown.Group` with zero padding and gap.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
