---
pr: 2235
title: "fix(search): local client side filter"
date: 2026-03-27
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
severity: user-facing
source: enriched
---

# fix(search): local client side filter

[#2235](https://github.com/macro-inc/macro/pull/2235), merged 2026-03-27.

## Symptom

Local fuzzy search in folder views returned non-folder items.

## Root cause

The relevant presets in `soup-filter-presets.ts` had empty `clientFilters` even though the backend returned folder results.

## Fix

Add the `folders` client filter to both presets. It constrains the local matches to folders as well.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
