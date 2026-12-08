---
pr: 9058
title: "fix(calendar): keep the guest editors whole when the event sits low"
date: 2026-10-28
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/preview-adapters.tsx"
  - "apps/web/src/features/calendar-view/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep the guest editors whole when the event sits low

[#9058](https://github.com/macro-inc/macro/pull/9058), merged 2026-10-28.

## Symptom

Opening Forward invitation or Add guests low in the calendar window could squeeze the guest list until it was barely visible.

## Root cause

Floating UI capped the popover height to the available space below. That cap prevented overflow, so the placement logic did not flip it above the button.

## Fix

`EventGuests.tsx` updates the flip and overlap behavior so the editor can use the available room above its trigger. The attendee controls remain visible in a short window.

## How it was found

_not recorded_

## Prevention

`calendar-view/browser-test/event-details.browser.e2e.ts` exercises the constrained guest editors, and the calendar agent guide records placement behavior.

## Prior art

None found.
