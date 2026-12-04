---
pr: 13091
title: "fix(calendar): keep the header steady while paging and loading"
date: 2026-12-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/header/fixture-state.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/fixture.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/header.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/index.html"
  - "apps/web/src/features/calendar-view/browser-test/header/port.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-hotkeys.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-search.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-ui-flag.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-view-context.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/layout-utils.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/split-router.ts"
  - "apps/web/src/features/calendar-view/browser-test/header/stubs/view-shell.tsx"
  - "apps/web/src/features/calendar-view/browser-test/header/vite.config.ts"
  - "apps/web/src/features/calendar-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/calendar-view/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar-view/components/month-title-width.tsx"
  - "apps/web/src/features/calendar-view/views/CalendarMainSkeleton.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/utils/calendar-label.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep the header steady while paging and loading

[#13091](https://github.com/macro-inc/macro/pull/13091), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The desktop Calendar header collapses its labels by measuring its own controls: Search to its icon, the view tabs to a menu, New to +, then the month title shortens and drops its year, and Today shows the date number last. What fits depends on the title's width, so it changes with the month shown. In a Month view at the same pane width, May keeps the view tabs down to a 724px pane and September only to 788px, and New and inline Search move by the same 64px. Paging between months at those widths makes labels appear and disappear, and the grid moves when the header's row count changes.

The loading header also lagged the loaded one. Its title was a step behind ("Sep" where the header showed "Sep 2026"), it had no Search placeholder in the collapse, and between 362px and 398px it took two rows where the header took one, so the grid jumped when the calendar loaded.

## Fix

The title always reserves the width of the year's longest month at its current length ("September 2026", "Sep 2026" or "Sep" in English), in the interface's language. An invisible, `aria-hidden` copy stacks all twelve labels in the title's grid cell, drawn with CSS `content` so it adds no text to the page. Its digits are tabular, so the next year's titles are as wide as this year's. The collapse then measures the same width for every month, and every month collapses at the same pane widths.

The loading header runs the same collapse over placeholders sized like the real controls. Each placeholder holds its control's translated label, padded by that control's padding, icons and caret, so it collapses and wraps where the header does in any language. Its title uses the same reserved width and format.

When even the shortest labels don't fit, the row wraps, and the wrapped controls end at the right edge.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/browser-test/header/fixture-state.ts`
- `apps/web/src/features/calendar-view/browser-test/header/fixture.tsx`
- `apps/web/src/features/calendar-view/browser-test/header/header.browser.e2e.ts`
- `apps/web/src/features/calendar-view/browser-test/header/index.html`
- `apps/web/src/features/calendar-view/browser-test/header/port.ts`
- `apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-hotkeys.ts`
- `apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-search.tsx`
- `apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-ui-flag.ts`
- `apps/web/src/features/calendar-view/browser-test/header/stubs/calendar-view-context.ts`
- `apps/web/src/features/calendar-view/browser-test/header/stubs/layout-utils.ts`
- `apps/web/src/features/calendar-view/browser-test/header/stubs/split-router.ts`
- `apps/web/src/features/calendar-view/browser-test/header/stubs/view-shell.tsx`
- `apps/web/src/features/calendar-view/browser-test/header/vite.config.ts`
- `apps/web/src/features/calendar-view/browser-test/playwright.config.ts`
- `apps/web/src/features/calendar-view/browser-test/vite.config.ts`

## Prior art

_not recorded_
