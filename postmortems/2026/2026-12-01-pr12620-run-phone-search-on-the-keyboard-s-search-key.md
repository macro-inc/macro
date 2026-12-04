---
pr: 12620
title: "fix(search): run phone Search on the keyboard's Search key"
date: 2026-12-01
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/mobile/MobileSearchInput.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchInput.tsx"
  - "apps/web/src/features/universal-input/browser-test/feature-flags-fixture.ts"
  - "apps/web/src/features/universal-input/browser-test/global-search-service-fixture.ts"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): run phone Search on the keyboard's Search key

[#12620](https://github.com/macro-inc/macro/pull/12620), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Phone Search's keyboard key added a line break instead of searching: when the universal input landed, the field became a textarea with `enterkeyhint="enter"` and lost its Enter handling, and its tests were changed to expect the new line. While the field is a search, the key now reads Search, and Return runs the full-text search (the same call as tapping "Search full text for …") and drops the keyboard to show the results, as Mail's phone field does; with typed search on, an operator still being typed at the end (`after:`, `from:`) gets a space first, as Search's opener already does, so the results replace its suggestion rows. Return is read from the line break it would insert (`beforeinput`), which an input method's candidate commit never sends, and while Universal Input's form is showing the field stays that composer's editor and Return still adds a line; the agent guide and the customer Search page describe the key.

Unrelated work included: the phone browser test that opens a filtered channel hit had gone stale since channel message results are named by their channel (an unnamed one reads "Unknown channel"); its fixture search reply now carries the channel's name, as the service sends it, and the test taps that name. The test that replaces phone Search's starters with Universal Input's card had broken when the starters went behind the typed-search flag; the browser fixture gains a `typed-search` switch and that test turns it on.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/mobile/MobileSearchInput.test.tsx`
- `apps/web/src/features/universal-input/browser-test/feature-flags-fixture.ts`
- `apps/web/src/features/universal-input/browser-test/global-search-service-fixture.ts`
- `apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts`

## Prior art

_not recorded_
