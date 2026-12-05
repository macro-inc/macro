---
pr: 13112
title: "fix(split-layout): activate a clicked split when its row opens in place"
date: 2026-12-02
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/focus-browser-test/fixture.tsx"
  - "apps/web/src/components/app/split-layout/focus-browser-test/split-focus.browser.e2e.ts"
  - "apps/web/src/components/app/split-layout/focus-browser-test/stand-ins/split-panel.tsx"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker-order.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(split-layout): activate a clicked split when its row opens in place

[#13112](https://github.com/macro-inc/macro/pull/13112), merged 2026-12-02.

## Symptom

Clicking a row in an inactive Tasks or Mail split could open the item there while keyboard input remained in another split.

## Root cause

Opening replaced the focused row before the split focus tracker's delayed update ran, leaving focus on the page.

## Fix

The split focus tracker captures the pressed split and focus synchronously. If the row vanishes shortly after that press, it activates the pressed split unless another activation has already won.

## How it was found

A development click trace showed the row disappearing before the delayed focus update.

## Prevention

`focus-browser-test/split-focus.browser.e2e.ts` checks opening a row in place, and `splitFocusTracker-order.test.ts` covers activation ordering.

## Prior art

None found.
