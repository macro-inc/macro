---
pr: 8873
title: "fix(calendar): keep event details beside the event when sections load late"
date: 2026-10-27
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/fixture.tsx"
  - "apps/web/src/features/calendar-view/browser-test/index.html"
  - "apps/web/src/features/calendar-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/calendar-view/browser-test/preview-adapters.tsx"
  - "apps/web/src/features/calendar-view/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep event details beside the event when sections load late

[#8873](https://github.com/macro-inc/macro/pull/8873), merged 2026-10-27.

## Symptom

A calendar details popover could jump above its event after a pending join request loaded.

## Root cause

The general floating-position fallback list allowed end alignment, so a delayed section changing the height could move the popover to the opposite edge.

## Fix

The event details popover limits `flip` to `left-start` and uses sliding to fit vertically. This preserves the event-side alignment as the content grows.

## How it was found

A development reproduction showed the popover jump once a pending join request arrived.

## Prevention

`apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts` covers delayed requests on desktop and phone and placement in a short viewport.

## Prior art

None found.
