---
pr: 3029
title: "fix(search): navigating should not refocus search bar"
date: 2026-05-04
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-filters-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/search-controllers.ts"
severity: user-facing
source: enriched
---

# fix(search): navigating should not refocus search bar

[#3029](https://github.com/macro-inc/macro/pull/3029), merged 2026-05-04.

## Symptom

Navigating to a search view could steal keyboard focus for the search editor.

## Root cause

The filters bar passed an autofocus prop when there was no initial search text, so focus could occur without an explicit search action.

## Fix

Remove automatic focus in `soup-filters-bar.tsx` and route sidebar Search clicks and the slash shortcut through `requestSearchFocus`. The split controller queues a request if the editor has not registered yet.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2431](https://github.com/macro-inc/macro/pull/2431): Earlier change to focus the search editor when search is already open.
