---
pr: 3946
title: "fix(search): exclude crm entities from search view, filter ws-inserted entities client-side"
date: 2026-06-10
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/command/CommandMenu.tsx"
  - "js/app/packages/app/component/command/category-search-filters.ts"
  - "js/app/packages/app/component/next-soup/filters/configs/entity.ts"
  - "js/app/packages/app/component/next-soup/filters/configs/index.ts"
  - "js/app/packages/app/component/next-soup/filters/predicates.ts"
  - "js/app/packages/app/component/next-soup/soup-view/create-search-state.ts"
severity: user-facing
source: backfilled
---

# fix(search): exclude crm entities from search view, filter ws-inserted entities client-side

[#3946](https://github.com/macro-inc/macro/pull/3946), merged 2026-06-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Excludes CRM rows from the search view's soup call (alongside the existing foreign-entity exclusion) and adds a `search-supported` client filter so websocket-inserted entities (e.g. GitHub PRs) can't bypass the server filters and land in the feed. Also fixes uncategorized Cmd+K searches opening the search view with empty filters, which wiped the exclusions entirely.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
