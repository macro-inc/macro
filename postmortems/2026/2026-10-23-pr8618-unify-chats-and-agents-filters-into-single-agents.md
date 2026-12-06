---
pr: 8618
title: "fix(home): unify chats and agents filters into single agents filter"
date: 2026-10-23
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeFilters.tsx"
  - "apps/web/src/features/home/home-facets.ts"
  - "apps/web/src/features/home/persistence.ts"
  - "apps/web/src/features/home/queries/home-search.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/features/home/types.ts"
  - "apps/web/src/features/home/work-feed/home-scope.ts"
severity: user-facing
source: enriched
---

# fix(home): unify chats and agents filters into single agents filter

[#8618](https://github.com/macro-inc/macro/pull/8618), merged 2026-10-23.

## Symptom

Home offered separate Chats and Agents filters.

## Root cause

The Home facets treated the legacy chat and agent session entities as independent type selections.

## Fix

Remove the Chats option and have the Agents facet match both entity types in `home-facets.ts`. Apply the same combined scope to Home search and the work feed.

## How it was found

_not recorded_

## Prevention

Update the expected agent and chat scope in `features/home/queries/use-home-query.test.ts`.

## Prior art

None found.
