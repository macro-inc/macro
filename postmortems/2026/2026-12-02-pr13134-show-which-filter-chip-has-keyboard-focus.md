---
pr: 13134
title: "fix(search): show which filter chip has keyboard focus"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/browser-test/chip-focus.browser.e2e.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/browser-test/chip-focus.html"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/browser-test/chip-focus.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/browser-test/playwright.config.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facet-chip.tsx"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): show which filter chip has keyboard focus

[#13134](https://github.com/macro-inc/macro/pull/13134), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

With typed operators off, the Search view's filter chips are in the Tab order, but a focused chip looked like every other one: `ButtonGroup.Button` hides its outline on `focus-visible`, and the group's ring only covers input controls. Each chip button (value, any of/all of, clear) in `search-facet-chip.tsx` now shows its hover tint on keyboard focus, the `keyboard:…focus-visible:bg-button-tertiary-hover` style Button's row variant uses. Search's list tint (`bg-list-hover`, 3%) was tried first but is fainter than the chips' own hover, nearly invisible in dark mode. The shared `ButtonGroup.Button` is left as it is, for the app-wide focus-ring work.

`filters-bar/search/browser-test/chip-focus.browser.e2e.ts` mounts a Type and a Tags chip with the app's styles in the light and dark themes, Tabs through them and compares computed backgrounds: the focused chip is tinted, the unfocused one is not, and the focus tint equals the hover tint. It replaces a unit test that only read class names. Run it from `apps/web` with `bunx playwright test --config src/features/next-soup/soup-view/filters-bar/search/browser-test/playwright.config.ts`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/search/browser-test/chip-focus.browser.e2e.ts`
- `apps/web/src/features/next-soup/soup-view/filters-bar/search/browser-test/chip-focus.html`
- `apps/web/src/features/next-soup/soup-view/filters-bar/search/browser-test/chip-focus.tsx`
- `apps/web/src/features/next-soup/soup-view/filters-bar/search/browser-test/playwright.config.ts`

## Prior art

_not recorded_
