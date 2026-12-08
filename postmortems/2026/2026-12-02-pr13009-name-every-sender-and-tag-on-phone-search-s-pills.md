---
pr: 13009
title: "fix(search): name every sender and tag on phone Search's pills"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.test.tsx"
  - "apps/web/src/features/command/mobile/search-starters.test.ts"
  - "apps/web/src/features/command/mobile/search-starters.ts"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): name every sender and tag on phone Search's pills

[#13009](https://github.com/macro-inc/macro/pull/13009), merged 2026-12-02.

## Symptom

On phone Search, From and Tag pills could display only the last sender or tag. Tapping
the pill could erase all values of that kind.

## Root cause

The starter reader kept the last value, and `startSearchOperator` removed the existing
operators before writing a bare one.

## Fix

`apps/web/src/features/command/mobile/search-starters.ts` records every value and its OR
relationship. The pills format the query's alternatives and conjunctions and keep
multiple values when tapped.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/mobile/MobileSearchStarters.test.tsx` and
`search-starters.test.ts` cover the labels and preservation. The phone input browser
test exercises the starter pills.

## Prior art

- [#13004](https://github.com/macro-inc/macro/pull/13004): Fixes the same last-value and destructive tap behavior on the Type pill.
