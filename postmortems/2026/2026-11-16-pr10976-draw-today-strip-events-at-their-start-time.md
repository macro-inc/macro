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
source: backfilled
---

# fix(suggestions): draw Today strip events at their start time

[#10976](https://github.com/macro-inc/macro/pull/10976), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Home's Today strip drew any event starting after about 4:40pm at 4:40pm. `layoutDay` capped a chip's start at 72% of the strip so its 28%-wide chip always fit, so a 6pm event's chip ended near 6pm instead of starting there, and every evening event piled up at the same spot.

## Fix

- `core/day.ts`: a chip starts at its event's start time and carries its own `width`, narrowed to end at 8pm instead of being moved earlier. Lanes use that width. A chip is never narrower than half an hour of the strip, so only an event in the last half hour is drawn ending at the edge rather than as an empty box past it.
- `components/today-timeline.tsx`: chips use the chip's width, and each chip's tooltip names the event and its time range, since a narrowed chip can cut off its title.
- Tests: unit cases for an evening event, late events on separate rows, the half-hour minimum and full width. A new `?day=evening` browser fixture (now 6:15pm, events at 6pm and 7:30pm) checks chips against the hour lines, stays inside the strip, and shows the tooltip. The suggestions Playwright suite now pins `en-US`, the locale its labels are asserted in.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/suggestions/browser-test/fixture.tsx`
- `apps/web/src/features/suggestions/browser-test/home.browser.e2e.ts`
- `apps/web/src/features/suggestions/browser-test/playwright.config.ts`
- `apps/web/src/features/suggestions/core/day.test.ts`

## Prior art

_not recorded_
