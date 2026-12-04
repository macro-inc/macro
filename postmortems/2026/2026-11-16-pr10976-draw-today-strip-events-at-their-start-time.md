---
pr: 10976
title: "fix(suggestions): draw Today strip events at their start time"
date: 2026-11-16
area: "suggestions"
crates:
  - "web"
paths:
  - "apps/web/src/features/suggestions/browser-test/fixture.tsx"
  - "apps/web/src/features/suggestions/browser-test/home.browser.e2e.ts"
  - "apps/web/src/features/suggestions/browser-test/playwright.config.ts"
  - "apps/web/src/features/suggestions/components/today-timeline.tsx"
  - "apps/web/src/features/suggestions/core/day.test.ts"
  - "apps/web/src/features/suggestions/core/day.ts"
  - "apps/web/src/lib/i18n/locales/en/suggestions.ts"
severity: user-facing
source: enriched
---

# fix(suggestions): draw Today strip events at their start time

[#10976](https://github.com/macro-inc/macro/pull/10976), merged 2026-11-16.

## Symptom

Home's Today strip drew evening events at the same earlier position.

## Root cause

`layoutDay` capped a chip's start at 72% of the strip to keep its fixed-width chip inside the timeline.

## Fix

`core/day.ts` positions chips by actual start time and narrows them near the end. The timeline uses each chip's width and adds a title and time tooltip.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/suggestions/core/day.test.ts` and `browser-test/home.browser.e2e.ts` cover late events and display.

## Prior art

None found.
