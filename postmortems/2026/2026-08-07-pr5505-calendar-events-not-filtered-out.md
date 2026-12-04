---
pr: 5505
title: "fix(soup): calendar events not filtered out"
date: 2026-08-07
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/companies/Company/use-company-emails-query.ts"
  - "apps/web/src/features/contacts/Contact/use-contact-emails-query.ts"
  - "apps/web/src/features/next-soup/debug/DocumentWherePlayground.tsx"
  - "apps/web/src/features/next-soup/filters/filter-store/compile.test.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/compile.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/types.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.test.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.ts"
  - "apps/web/src/features/next-soup/sidebar/soup-filter-presets.test.ts"
  - "apps/web/src/features/next-soup/sidebar/soup-filter-presets.ts"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/lib/queries/soup/backfill.ts"
  - "apps/web/src/lib/queries/soup/graphql/ast.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/ast.ts"
severity: user-facing
source: enriched
---

# fix(soup): calendar events not filtered out

[#5505](https://github.com/macro-inc/macro/pull/5505), merged 2026-08-07.

## Symptom

Calendar events could appear in Soup lists intended for other entity types, including company and contact email lists.

## Root cause

The affected queries and filter compiler omitted a calendar-event exclusion when building their requests.

## Fix

The filter store supports explicit calendar-event ID filters and emits exclusions where required. `use-company-emails-query.ts` and `use-contact-emails-query.ts` also exclude calendar events explicitly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
