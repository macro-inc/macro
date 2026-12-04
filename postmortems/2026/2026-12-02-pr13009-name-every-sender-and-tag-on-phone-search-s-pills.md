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
source: backfilled
---

# fix(search): name every sender and tag on phone Search's pills

[#13009](https://github.com/macro-inc/macro/pull/13009), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The precedent is the desktop Search field, as in #13004: each operator stays as typed and nothing is removed unless the person deletes it. Unlike `type:`, which an item has one of so a repeated one is an alternative, `from:` and `tag:` written one after the other must all hold, and only an `OR` between two of them makes them alternatives. The pill follows the search's reading:

- `searchStarterValues` now records, for each value, whether an `OR` joins it to the one before, by the same rule the search reads with: an `OR` directly between two of them.
- The From and Tag pills name every value once, as alternatives within an `OR` group and as all holding across groups, in the interface locale (`Intl.ListFormat`): **You or pat@example.com**, **a and b**, **a or b and c**.
- Tapping a From or Tag pill that names several values keeps them. It moves them to the end, joined as they were, and writes `OR from:` or `OR tag:` after them. The next value is an alternative, and its suggestions open there, as a starter's always do. Without the `OR`, a new sender would have to hold as well, which finds nothing. A value still being typed is replaced, and one value (or one written twice) still rewrites to pick again.
- The label no longer has a fallback after Date; every starter returns from its own branch.

## How it was found

_not recorded_

## Prevention

- `search-starters.test.ts`: From and Tag labels name every value as the search joins them (alternatives, all holding, a mix, a repeat). A tap keeps several senders or tags and joins the next one at the end, replaces a value still being typed, and treats one value written twice as one. The old expectation that a tap drops ORed tags is replaced.
- `MobileSearchStarters.test.tsx` renders the real pills: with `from:me OR from:pat@example.com budget` the From pill is **You or pat@example.com**, and tapping it keeps both. This fails on #13004's code.
- `mobile-input.browser.e2e.ts` (phone 390 and tablet, touch): the From pill names both senders (**You or** the fixture teammate's address), and a tap keeps both senders, writes `OR from:` and opens the people suggestions.

## Prior art

_not recorded_
