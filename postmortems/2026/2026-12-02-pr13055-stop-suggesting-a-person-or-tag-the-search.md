---
pr: 13055
title: "fix(search): stop suggesting a person or tag the search already names"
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

# fix(search): stop suggesting a person or tag the search already names

[#13055](https://github.com/macro-inc/macro/pull/13055), merged 2026-12-02.

## Symptom

Search suggestions offered people and tags already named in the query, so selecting them could add duplicate operators.

## Root cause

`searchOperatorCompletions` did not exclude active person or tag values when building suggestions.

## Fix

Filter active person and tag values from their respective suggestions. The shared completions apply to desktop Search, phone filters, and Command K.

## How it was found

_not recorded_

## Prevention

Updated `next-soup/core/search-operator-completions.test.ts`.

## Prior art

None found.
