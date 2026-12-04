---
pr: 13030
title: "fix(search): keep the last results under Searching... through a type: change"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/create-search-state.ts"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.test.ts"
  - "apps/web/src/features/next-soup/soup-view/first-row-focus.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/soup/search/create-search-state.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): keep the last results under Searching... through a type: change

[#13030](https://github.com/macro-inc/macro/pull/13030), merged 2026-12-02.

## Symptom

Changing a Search type operator could erase the previous results and leave a blank list while the next query loaded.

## Root cause

`baseEntities` applied new operators to held rows, and the generic loading block then replaced the Searching row. An empty page could also be treated as the complete current result before pagination finished.

## Fix

`soup-view-context.tsx` tracks kept rows separately and reads through empty result pages. `soup-view.tsx` keeps the Searching row visible, and `first-row-focus.ts` respects user-moved focus.

## How it was found

Development observations showed the search list blank for up to 1.7 seconds.

## Prevention

`soup-view-context.mount.test.tsx`, `first-row-focus.test.ts`, and `use-soup-view-hotkeys.test.ts` cover pending rows and focus.

## Prior art

- [#12756](https://github.com/macro-inc/macro/pull/12756): Introduced keeping previous results while a search loads.
