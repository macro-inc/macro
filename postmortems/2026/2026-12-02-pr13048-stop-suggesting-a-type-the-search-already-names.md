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
source: enriched
---

# fix(search): stop suggesting a type the search already names

[#13048](https://github.com/macro-inc/macro/pull/13048), merged 2026-12-02.

## Symptom

Search suggestions offered entity kinds and file types that the query already named, including aliases of those kinds.

## Root cause

The `type:` completion path built its rows without excluding kinds already set by preceding operators.

## Fix

In `search-operator-completions.ts`, the rows exclude kinds and file types recognized by `searchOperatorTypeNamed`. This also excludes a canonical kind when the draft used an alias.

## How it was found

_not recorded_

## Prevention

`search-operator-completions.test.ts` and the universal-input `global-search.browser.e2e.ts` and `mobile-input.browser.e2e.ts` cover duplicate filtering.

## Prior art

None found.
