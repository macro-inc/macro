---
pr: 2431
title: "fix: focus search input if search is already open"
date: 2026-04-07
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: enriched
---

# fix: focus search input if search is already open

[#2431](https://github.com/macro-inc/macro/pull/2431), merged 2026-04-07.

## Symptom

The Search shortcut did not refocus the input when Search was already the active split.

## Root cause

`registerSidebarHotkeys` in `sidebar.tsx` had no active-search branch that redirected focus to the existing input.

## Fix

`SoupSearchbar` marks the input with `data-soup-search`. The ordinary Search shortcut finds that input inside the active Search split, focuses it, and returns before opening another view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
