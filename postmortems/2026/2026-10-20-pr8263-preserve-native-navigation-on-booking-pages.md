---
pr: 8263
title: "fix(scheduling): preserve native navigation on booking pages"
date: 2026-10-20
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/routes/public-booking-shell.test.tsx"
  - "apps/web/src/routes/public-booking-shell.tsx"
  - "apps/web/src/routes/shells.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(scheduling): preserve native navigation on booking pages

[#8263](https://github.com/macro-inc/macro/pull/8263), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Opening a booking mention in the native iOS or Android app leaves users on a page without app navigation. An exit must remain available even when the booking link is loading, unavailable, or showing a private receipt.

Task: MACRO-3904

## Fix

- Add one sticky **Back to Macro** control in the booking route shell, outside page loading boundaries.
- Replace the current route through the router, preserving native hash routing and avoiding a webview reload or an extra booking history entry.
- Respect the shared top and horizontal safe-area insets and provide the standard navigation haptic.
- Keep browser pages and embedded booking dialogs unchanged.
- Cover route replacement, suspended content, receipts, and browser/embed visibility with regression tests; document the behavior in the calendar agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/routes/public-booking-shell.test.tsx`

## Prior art

_not recorded_
