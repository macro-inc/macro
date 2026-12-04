---
pr: 13020
title: "fix(search): keep a result's matches from every page on its one row"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/universal-input/browser-test/global-search-service-fixture.ts"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "apps/web/src/lib/queries/soup/search.test.tsx"
  - "apps/web/src/lib/queries/soup/search.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): keep a result's matches from every page on its one row

[#13020](https://github.com/macro-inc/macro/pull/13020), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Since the search service's page merge was rebuilt to page without repeating or losing a result, a page ends exactly where its result budget runs out. A result whose hits fall on both sides of that point comes back on the next page with its remaining hits: an email thread with several matching messages, or a chat matched both by its name and by its content. Channel messages (one result per message) and documents (whose chunks stay on one page) are not affected.

Every web surface reads those pages through `useSearchSoupQuery`, whose `select` flattened them into one list. The repeated result then appeared twice, and each consumer kept one page's copy:

- `createSearchState` (Search, Command K's search draft, phone full text) keeps the first row per id, so the later page's matches never render and **Show N matches** undercounts.
- Mail's membership lookup builds an id map from the same data, which keeps the last row, so the thread shows only the later page's matches.

## Fix

`select` now lists each result once, at the position it first came, and adds a later page's hits to that row the way one page already lists an entity's hits (`getSearchData` builds a row from all of its result's hits):

- content hits in the order they came, a hit two pages both carry kept once (same kind, location and text);
- the name highlight the first page found, else the later one;
- every sender highlight term.

Rows are keyed by type and id. Nothing else changes: no new cache or state, and the merge runs on the pages the query already holds.

## How it was found

_not recorded_

## Prevention

- `search.test.tsx`: two pages where an email thread repeats with one shared and one new hit, and a chat matched by name on the first and content on the second, list one row each with every hit. On main the list has five rows.
- The universal-input browser fixture's search service can now return a document whose matches split across two pages. In Command K's search draft (desktop), the row offers **Show 2 matches**, then **Show 4 matches** after **Load more**, still as one row. On phone and tablet (390 and 1024, touch), phone full text loads the next page and the row offers **Show 4 matches**. Both fail on main.

## Prior art

_not recorded_
