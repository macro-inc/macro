---
pr: 12729
title: "fix(calendar): keep the color picker inside the window"
date: 2026-12-01
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/colors.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/colors.tsx"
  - "apps/web/src/features/calendar/components/calendar-color-picker.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): keep the color picker inside the window

[#12729](https://github.com/macro-inc/macro/pull/12729), merged 2026-12-01.

## Symptom

The calendar color picker could extend beyond the viewport and hide its heading or controls.

## Root cause

In `calendar-color-picker.tsx`, placement assumed the popover could fit fully on one side of its trigger.

## Fix

Allow the picker to flip to the opposite side and overlap the trigger when neither side has enough room. Apply the same picker behavior in the sidebar and Calendar settings.

## How it was found

_not recorded_

## Prevention

Add midpoint, short viewport, and keyboard cases in `features/calendar/browser-test/colors.browser.e2e.ts`.

## Prior art

None found.
