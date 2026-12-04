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
source: backfilled
---

# fix(calendar): keep the color picker inside the window

[#12729](https://github.com/macro-inc/macro/pull/12729), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A calendar's color picker, in the Calendar sidebar and in Settings → Calendar, ran off the top or bottom of the window when its square sat too far from both edges for the whole picker to fit above or below it, hiding its heading and Close button or Reset to default. Its popover now flips only to the other side and overlaps its square when neither side has room, the options the calendar's guest editors use, and the colors browser suite checks the picker from a mid-window row in both surfaces at 900px and 640px, and from the keyboard.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/browser-test/colors.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/colors.tsx`

## Prior art

_not recorded_
