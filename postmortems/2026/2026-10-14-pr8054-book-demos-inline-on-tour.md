---
pr: 8054
title: "fix(marketing): book demos inline on /tour"
date: 2026-10-14
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.tsx"
  - "apps/marketing/src/features/marketing/components/sales/DemoBookingInline.tsx"
  - "apps/marketing/src/features/marketing/components/sales/SalesCalculator.tsx"
  - "apps/marketing/src/features/marketing/views/SalesPage.tsx"
  - "apps/marketing/src/features/marketing/views/sales-page.css"
severity: user-facing
source: backfilled
---

# fix(marketing): book demos inline on /tour

[#8054](https://github.com/macro-inc/macro/pull/8054), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

#7991 moved demo booking from cal.com to Macro booking links and dropped the inline cal.com booker from `/tour` (the Instagram ad landing page). The booking section became a single "Pick a time" link, and the hero and calculator "Book a demo" CTAs opened the site dialog instead of scrolling to the booker.

## Fix

- `DemoBookingInline`: frames the Macro demo booking page (`DEMO_BOOKING_URL`'s path) in the `#book` section. Like the old embed, it loads only once the visitor nears it. Bookings fire `handleDemoBooked` (same `macro:booking-made` message the dialog listens for). A refused frame falls back to a "Pick a time" link.
- `SalesPage`: the hero and calculator CTAs scroll to the inline booker again. They cancel the click, so `DemoBookingDialog` doesn't open. They stay links to the booking page, so new-tab clicks still work.
- `DemoBookingDialog`: exports `BOOKING_PATH`, `BOOKING_MADE` and the refused-frame check for reuse. The dialog's behaviour is unchanged.

Works with or without #8053 (standalone booking page): URLs, the embedded check and the booking message are unchanged there, and that PR makes the framed page much lighter.

## How it was found

_not recorded_

## Prevention

- Local dev server (Playwright, desktop 1440px and phone 390px): CTAs scroll to `#book` without opening the dialog; the frame loads with the booking path; layout fits at both widths. The dev server doesn't serve `/app`, so the real booker can't render locally.
- Production: injected the same frame into macro.com/tour. The Macro Demo booker rendered inline with available dates.
- `tsc --noEmit` for apps/marketing passes; biome (apps/web config) clean.
- Marketing vitest: all pass except `DummyWorkspace.test.tsx` (a ~340s timeout in a test this change doesn't touch).

Note: the closing section's `tour_closing_book_demo` click event goes away with its button; completed bookings are still tracked.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
