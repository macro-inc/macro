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
source: enriched
---

# fix(calendar): keep the header steady while paging and loading

[#13091](https://github.com/macro-inc/macro/pull/13091), merged 2026-12-03.

## Symptom

Paging between months could make the desktop Calendar header expand, collapse, or move
the grid. The loading header could also jump when the calendar appeared.

## Root cause

The layout measured the current month label, which varies by month. The loading header
used different labels and omitted the Search placeholder from its collapse calculation.

## Fix

`apps/web/src/features/calendar-view/components/month-title-width.tsx` reserves the
widest localized month label for each format. `Header.tsx` and
`views/CalendarMainSkeleton.tsx` share collapse behavior so loading and loaded control
sizes agree.

## How it was found

Header measurements showed that May and September collapsed at different pane widths.

## Prevention

`apps/web/src/features/calendar-view/browser-test/header/header.browser.e2e.ts` checks
header layout across months, widths, and loading state.

## Prior art

None found.
