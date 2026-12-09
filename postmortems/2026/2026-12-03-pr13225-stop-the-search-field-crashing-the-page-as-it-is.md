---
pr: 13225
title: "fix(search): stop the Search field crashing the page as it is torn down"
date: 2026-12-03
area: "search"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-highlight.test.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-highlight.ts"
severity: user-facing
source: enriched
---

# fix(search): stop the Search field crashing the page as it is torn down

[#13225](https://github.com/macro-inc/macro/pull/13225), merged 2026-12-03.

## Symptom

A development Search page could show an app error when the local GraphQL cache relinquished ownership and the route remounted.

## Root cause

Lexical called the operator plugin's root listener again during unregister. The callback read reactive names during teardown and reentered Solid disposal.

## Fix

Mark the plugin torn down before unregistering and have its root listener return without reading reactive state. Record the cleanup rule in `.agents/rules/web/solid.md`.

## How it was found

Error tracking showed Search-only crashes with a source-mapped stack ending at the plugin unregister.

## Prevention

`search-operator-highlight.test.ts` checks disposal during a reactive rerun and no drawing after teardown.

## Prior art

None found.
