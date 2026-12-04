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
source: backfilled
---

# fix(search): name every ORed type on phone Search's Type pill

[#13004](https://github.com/macro-inc/macro/pull/13004), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The precedent is the desktop Search field. With typed search on, desktop has no filter bar: each ORed type is its own operator in the field, edited in place, and nothing is removed unless the person deletes it.

- The Type pill names every kind the search reads, once and in typed order, as alternatives in the interface locale (`Intl.ListFormat` disjunction): **Tasks or Calendar**, **Docs, Tasks, or pdf**. Two names for one kind (`type:event OR type:meeting`) read as one, **Calendar**.
- Tapping the Type pill while it names several kinds keeps them and writes `type:` at the end, so the suggestions open for one more; a repeated `type:` joins as an alternative, so no `OR` is written. A `type:` still being typed is replaced as before. With one kind, a tap still rewrites it to pick again.
- `searchStarterValue` becomes `searchStarterValues` (every value, in order), and `searchStarterLabel` takes that list; the other pills keep reading the last value.

## How it was found

_not recorded_

## Prevention

- `search-starters.test.ts`: the label names every kind as alternatives, each once; a tap keeps several types and starts another, replaces a type still being typed, and treats two names for one kind as one. The old expectation that a tap drops both ORed types is replaced.
- `MobileSearchStarters.test.tsx` renders the real pills: with `budget type:task OR type:meeting` the Type pill is **Tasks or Calendar**, and tapping it keeps both (fails on main: no such pill).
- `mobile-input.browser.e2e.ts` (phone 390 and tablet, touch): the pill reads **Tasks or Calendar**, a tap keeps both types and opens the type suggestions, and picking one more makes it **Tasks, Calendar, or Channels**.

## Prior art

_not recorded_
