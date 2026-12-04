---
pr: 13539
title: "fix(scheduling): make a booking page's month one Tab stop"
date: 2026-12-04
area: "scheduling"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/booking-page-text.ts"
  - "apps/web/src/features/scheduling/components/booking-picker.test.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-04-pr13539-make-a-booking-page-s-month-one-tab-stop.md"
severity: user-facing
source: written
---

# fix(scheduling): make a booking page's month one Tab stop

[#13539](https://github.com/macro-inc/macro/pull/13539), merged 2026-12-04.

## Symptom

On a public booking page and a form's booking step, keyboard users tabbed through every open day of the month to reach the times. Choosing a time with Enter opened the details step with focus on the page body, and going back lost it again.

## Root cause

The month was a hand-built grid of ghost Buttons, each in the Tab order, with no grid semantics or arrow-key handling, unlike the app's date pickers. Swapping the times for the details step unmounted the focused button and nothing took focus.

## Fix

The grid is built on `@corvu/calendar`, as `@ui` `Calendar` is: one roving Tab stop with arrows, Home/End and Page Up/Down, never before today. The focused day lives beside the shown month, so it survives the remount after the details step, resets on a time zone change, and moves into a shorter month at its last day (corvu alone carried Jan 31 to March 3 while February showed, leaving no Tab stop). Choosing a time focuses the details heading; Choose another time focuses that time again.

## How it was found

Keyboard and accessibility pass over the booking page.

## Prevention

`booking.browser.e2e.ts` runs the keyboard cases in a browser west of UTC at a fixed clock, on desktop and phone: one Tab stop, every key, never before today, a time zone already in tomorrow, a month too short for the focused date (fails without the fix), and focus following a time to the details step and back.

## Prior art

- [#13278](https://github.com/macro-inc/macro/pull/13278): Same failure in another surface (extra Tab stops and focus lost on a step change), fixed with one roving Tab stop and focus captured and restored.
- [#13392](https://github.com/macro-inc/macro/pull/13392): Same file and browser suite; not the same bug.
