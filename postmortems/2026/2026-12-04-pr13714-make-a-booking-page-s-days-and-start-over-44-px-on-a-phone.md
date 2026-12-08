---
pr: 13714
title: "fix(scheduling): make a booking page's days and Start over 44 px on a phone"
date: 2026-12-04
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-form/browser-test/fixture.tsx"
  - "apps/web/src/features/block-form/browser-test/preview.browser.e2e.ts"
  - "apps/web/src/features/block-form/views/respond-view.tsx"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "postmortems/2026/2026-12-04-pr13583-make-a-booking-page-s-controls-44-px-tall-on-a-phone.md"
  - "postmortems/2026/2026-12-04-pr13714-make-a-booking-page-s-days-and-start-over-44-px-on-a-phone.md"
severity: user-facing
source: written
---

# fix(scheduling): make a booking page's days and Start over 44 px on a phone

[#13714](https://github.com/macro-inc/macro/pull/13714), merged 2026-12-04.

## Symptom

On a 390 px phone, a booking page's days were 41 px wide and a form booking step's 39 px, and the form preview's Start over was 36 px tall, under the app's 44 px touch target.

## Root cause

The days are the columns of a fixed-layout table, so their width is what the page's side margin, the card's padding and each cell's 2 px padding leave of the phone's width, divided by seven. A form adds a wider side margin (24 px) than the booking page (16 px). #13583 sized the picker's controls by height and never measured the days' width or the preview's own buttons.

## Fix

On a narrow touch screen the card's side padding goes from 20 px to 12 px, the day table reaches 4 px past it, the cells drop their padding, and a form takes the booking page's 16 px side margin. The days are about 44 px on a 360 px phone and 49 px on a 390 px one, on both pages. Both Start over buttons take `touch:min-h-11`. Desktop and wide touch screens are unchanged.

## How it was found

The dev check of #13583 measured every control on a touch phone and found the days and Start over still short.

## Prevention

The touch phone tests in `booking.browser.e2e.ts` and the form's `preview.browser.e2e.ts` now run at 360 px, the narrowest common phone, and check every day's width and height and both Start overs' height; a first version passed at 390 px but left the days at 41-43 px at 360 px. The form fixture had padded the respond view 16 px more than the app does, which hid the form step's shortfall; it now frames it as the app does.

## Prior art

- [#13583](https://github.com/macro-inc/macro/pull/13583): made the picker's other controls 44 px tall on touch with `touch:min-h-11`; it checked heights only, so the table's columns stayed short.
- [#11982](https://github.com/macro-inc/macro/pull/11982): CRM kept compact desktop controls and gave touch 44 px targets with touch-only sizing, the approach kept here.
