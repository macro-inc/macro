---
pr: 13021
title: "fix(sdk): yield a search result once when its matches span two pages"
date: 2026-12-02
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/search/namespace.ts"
  - "packages/sdk/tests/search.test.ts"
severity: user-facing
source: enriched
---

# fix(sdk): yield a search result once when its matches span two pages

[#13021](https://github.com/macro-inc/macro/pull/13021), merged 2026-12-02.

## Symptom

The SDK search iterator could yield the same item twice when its matches spanned two result pages, counting each yield toward `maxItems`.

## Root cause

`macro.search.all` forwarded each page's results without tracking previously yielded entity IDs.

## Fix

The SDK iterator remembers results by type and ID and merges later matching passages into the original hit. It yields each item once, while `page()` still returns individual server pages.

## How it was found

_not recorded_

## Prevention

`packages/sdk/tests/search.test.ts` covers cross-page deduplication and passage merging.

## Prior art

- [#11138](https://github.com/macro-inc/macro/pull/11138): Added `maxItems` handling for SDK iterators.
