---
pr: 4196
title: "fix(soup): add nested doctype and subtype support to front end soup AST utils"
date: 2026-06-18
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/app/component/next-soup/debug/DocumentWherePlayground.tsx"
  - "js/app/packages/app/component/next-soup/filters/configs/document-type-query.test.ts"
  - "js/app/packages/app/component/next-soup/filters/configs/document-type-query.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/compile.test.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/compile.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/index.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/query-store.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/types.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
severity: user-facing
source: enriched
---

# fix(soup): add nested doctype and subtype support to front end soup AST utils

[#4196](https://github.com/macro-inc/macro/pull/4196), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

The Documents view used a file-association filter, and the Soup query compiler lacked
support for nested document type and subtype clauses.

## Fix

`js/app/packages/app/component/next-soup/filters/configs/document-type-query.ts` builds
document filters by type. `filters/filter-store/compile.ts` normalizes and compiles
nested document expressions, and `js/app/packages/app/component/app-sidebar/sidebar.tsx`
uses the query builder for its Documents link.

## How it was found

_not recorded_

## Prevention

`js/app/packages/app/component/next-soup/filters/configs/document-type-query.test.ts`
and `filters/filter-store/compile.test.ts` add coverage for document type queries and
their compiled filters.

## Prior art

None found.
