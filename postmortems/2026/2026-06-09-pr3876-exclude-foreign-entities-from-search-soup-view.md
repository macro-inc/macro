---
pr: 3876
title: "fix(search): exclude foreign entities from search soup view"
date: 2026-06-09
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
severity: user-facing
source: backfilled
---

# fix(search): exclude foreign entities from search soup view

[#3876](https://github.com/macro-inc/macro/pull/3876), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Foreign entities (today only GitHub PRs) surface as rows in the search soup view, but search has no full-text match over them yet, so showing them is misleading and noisy. This filters the search view's soup feed on a foreign-entity record id that matches nothing, excluding all foreign entities — current and future — from search. Single line in the search preset. Temporary: remove it once search supports foreign entities (e.g. real PR search).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
