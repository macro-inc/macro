---
pr: 983
title: "fix: focus search input"
date: 2026-01-13
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
severity: user-facing
source: enriched
---

# fix: focus search input

[#983](https://github.com/macro-inc/macro/pull/983), merged 2026-01-13.

## Symptom

Activating search sometimes failed to focus the search box because the input was being unmounted.

## Root cause

`SearchBar` in `js/app/packages/app/component/UnifiedListView.tsx` tried to focus the input before the element for the selected view was available.

## Fix

`SearchBar` shares the input ID between rendering and the focus lookup, and defers the focus call when activating search. If the input is absent, a `MutationObserver` waits for it to mount and disconnects after focus or a timeout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#90](https://github.com/macro-inc/macro/pull/90): Earlier fix to the search bar's keyboard shortcut registration.
