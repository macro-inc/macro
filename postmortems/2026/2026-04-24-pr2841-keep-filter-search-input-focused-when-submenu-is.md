---
pr: 2841
title: "fix(ui): keep filter search input focused when submenu is open"
date: 2026-04-24
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(ui): keep filter search input focused when submenu is open

[#2841](https://github.com/macro-inc/macro/pull/2841), merged 2026-04-24.

## Symptom

The caret flashed and disappeared when opening a searchable filter submenu.

## Root cause

The menu library scheduled deferred autofocus on the empty submenu container. This could steal focus after the existing handler had focused the combobox.

## Fix

In `SearchableFilterSubmenu`, schedule focus on the input after opening. If the input blurs while the submenu is open, restore focus in a microtask. Cancel the frame and remove the blur listener on cleanup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2643](https://github.com/macro-inc/macro/pull/2643): It changed keyboard navigation for the same In and From submenus.
