---
pr: 13583
title: "fix(scheduling): make a booking page's controls 44 px tall on a phone"
date: 2026-12-04
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-form/browser-test/fixture.tsx"
  - "apps/web/src/features/block-form/browser-test/preview.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/components/fields.tsx"
  - "postmortems/2026/2026-12-04-pr13583-make-a-booking-page-s-controls-44-px-tall-on-a-phone.md"
severity: user-facing
source: written
---

# fix(scheduling): make a booking page's controls 44 px tall on a phone

[#13583](https://github.com/macro-inc/macro/pull/13583), merged 2026-12-04.

## Symptom

On a phone, a booking page's Name and email fields were 32 px tall and its times, confirm button and other buttons 36 px, under the app's 44 px touch target. A form's booking step showed the same.

## Root cause

The picker used the default `@ui` Input (`h-8`) and Button sizes, whose touch minimum is `touch:min-h-9` (36 px); nothing on the picker asked for the phone touch size other phone surfaces set themselves.

## Fix

The picker's time zone select, month arrows, Refresh, times, Try again, Choose another time, fields and confirm button take `touch:min-h-11` (the arrows also `touch:min-w-11`), so only touch devices change. The time zone field takes a class for it, leaving its other screens alone.

## How it was found

Phone usability pass over the public booking page.

## Prevention

`booking.browser.e2e.ts` and the form's `preview.browser.e2e.ts` measure each of those controls in a touch phone context (both fixtures now set `data-touch-device` as the app's boot does) and fail at 36 px without the fix; the booking page test also checks desktop stays compact.

## Prior art

- [#11982](https://github.com/macro-inc/macro/pull/11982): CRM kept compact desktop controls while giving touch 44 px targets with touch-only sizing, the approach used here.
