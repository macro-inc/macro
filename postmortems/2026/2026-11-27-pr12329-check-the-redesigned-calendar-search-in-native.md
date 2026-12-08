---
pr: 12329
title: "fix(desktop): check the redesigned Calendar search in native E2E and let clicks through hidden popups"
date: 2026-11-27
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Tooltip.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(desktop): check the redesigned Calendar search in native E2E and let clicks through hidden popups

[#12329](https://github.com/macro-inc/macro/pull/12329), merged 2026-11-27.

## Symptom

Native Linux calendar tests waited for a Search events button that no longer existed. On narrow layouts, hidden search UI could intercept calendar header clicks.

## Root cause

The redesign replaced the button with a labeled field and added requests without fixtures. Hidden popup content and its tooltip positioner still accepted pointer events.

## Fix

Find the field by its label and add the missing request fixtures. Let clicks pass through hidden results and tooltip wrappers in `CalendarSearch.tsx` and `Tooltip.tsx`.

## How it was found

Native smoke and full failures exposed the stale locator, and the updated narrow checks exposed blocked clicks.

## Prevention

Update `apps/web/tests/native/runner.ts`, `driver.ts`, and the bootstrap and server fixtures for the redesigned search and narrow header.

## Prior art

None found.
