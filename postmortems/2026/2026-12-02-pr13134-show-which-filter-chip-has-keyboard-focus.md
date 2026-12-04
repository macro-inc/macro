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
source: enriched
---

# fix(search): show which filter chip has keyboard focus

[#13134](https://github.com/macro-inc/macro/pull/13134), merged 2026-12-02.

## Symptom

With typed search disabled, tabbing to a Search filter chip gave no visible focus cue.

## Root cause

`ButtonGroup.Button` suppressed the visible outline and the group's focus ring covered input controls only.

## Fix

In `search-facet-chip.tsx`, the chip trigger uses a visible focus tint. Keyboard focus can be identified in both themes.

## How it was found

_not recorded_

## Prevention

`filters-bar/search/browser-test/chip-focus.browser.e2e.ts` compares focused and unfocused chips in light and dark themes.

## Prior art

- [#13126](https://github.com/macro-inc/macro/pull/13126): Made those Search chips openable from the keyboard.
