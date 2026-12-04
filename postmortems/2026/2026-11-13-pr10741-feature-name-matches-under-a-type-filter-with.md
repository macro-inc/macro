---
pr: 10741
title: "fix(search): feature name matches under a type filter, with properties"
date: 2026-11-13
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/queries/featured-documents.test.ts"
  - "apps/web/src/features/next-soup/queries/featured-documents.ts"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.test.ts"
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.test.ts"
  - "apps/web/src/features/next-soup/soup-view/featured-search-results.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): feature name matches under a type filter, with properties

[#10741](https://github.com/macro-inc/macro/pull/10741), merged 2026-11-13.

## Symptom

Featured Results could disappear when a type filter was set, and featured tasks lacked properties.

## Root cause

The search view mistook an exclusion placeholder for an explicit channel scope. Quick Access entries lacked task properties until the main search happened to return the same item.

## Fix

The search state distinguishes real channel scopes from exclusion placeholders. `featured-documents.ts` hydrates featured document and task IDs with Soup rows while preserving name-match membership.

## How it was found

Dev testing reproduced missing Featured Results and incomplete task rows.

## Prevention

`apps/web/src/features/next-soup/soup-view/create-search-state.test.ts`, `featured-search-results.test.ts`, and `queries/featured-documents.test.ts` cover scoping and hydration.

## Prior art

None found.
