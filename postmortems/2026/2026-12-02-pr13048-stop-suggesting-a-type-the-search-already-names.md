---
pr: 13048
title: "fix(search): stop suggesting a type the search already names"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/next-soup/core/search-operator-completions.test.ts"
  - "apps/web/src/features/next-soup/core/search-operator-completions.ts"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): stop suggesting a type the search already names

[#13048](https://github.com/macro-inc/macro/pull/13048), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

After `type:` beside types already in the search, the operator suggestions listed every type again. With `type:task OR type:meeting type:` they still offered type:task and type:calendar, and picking one wrote a duplicate operator that changed nothing. Desktop Search, Command K's **Search for** and phone Search (where the Type pill's tap opens these rows) share these suggestions.

`searchOperatorCompletions` now leaves out a `type:` row for a kind or file type that the operators before it already name, by any of its names: `type:meeting` names the calendar, so `type:ca` offers only call and canvas. The filter applies only where rows are listed, not in `offeredRows`, so `searchOperatorTypedWhole` still treats a repeat typed whole as a finished operator, and Enter and Tab behave as before. `typeGroupsBefore` now does the reading of `type:` operators before the token that `kindsNamed` used to do alone.

Behavior change: after a search that names documents, `type:` now offers the next file type (`type:markdown`) as its eighth row instead of `type:doc`. The Command K browser test that counts those rows now expects that.

Docs: the Search guide for agents and the customer Search page say repeated types aren't suggested.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/core/search-operator-completions.test.ts`
- `apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts`
- `apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts`

## Prior art

_not recorded_
