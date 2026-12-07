---
pr: 13004
title: "fix(search): name every ORed type on phone Search's Type pill"
date: 2026-12-02
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.tsx"
  - "apps/web/src/features/command/mobile/search-starters.test.ts"
  - "apps/web/src/features/command/mobile/search-starters.ts"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: enriched
---

# fix(search): name every ORed type on phone Search's Type pill

[#13004](https://github.com/macro-inc/macro/pull/13004), merged 2026-12-02.

## Symptom

The phone Search Type pill showed only the last ORed type, and tapping it could drop all selected types.

## Root cause

In `search-starters.ts`, the pill read the last matching value and reused a rewrite that removed all operators of that kind.

## Fix

Keep the ordered type list, deduplicate aliases, and format the alternatives in the interface locale. When several types are set, open suggestions for another type without removing them.

## How it was found

_not recorded_

## Prevention

Add multiple-type cases in `search-starters.test.ts`, `MobileSearchStarters.test.tsx`, and `mobile-input.browser.e2e.ts`.

## Prior art

- [#12821](https://github.com/macro-inc/macro/pull/12821): Added calendar aliases that the Type pill now treats as the same kind.
