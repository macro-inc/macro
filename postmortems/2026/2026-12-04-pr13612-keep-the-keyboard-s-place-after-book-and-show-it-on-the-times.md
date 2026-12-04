---
pr: 13612
title: "fix(scheduling): keep the keyboard's place after Book and show it on the times"
date: 2026-12-04
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-form/browser-test/fixture.tsx"
  - "apps/web/src/features/block-form/browser-test/preview.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/components/keyboard-adrift.ts"
  - "apps/web/src/features/scheduling/components/reschedule-form.tsx"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
  - "postmortems/2026/2026-12-04-pr13612-keep-the-keyboard-s-place-after-book-and-show-it-on-the-times.md"
severity: user-facing
source: written
---

# fix(scheduling): keep the keyboard's place after Book and show it on the times

[#13612](https://github.com/macro-inc/macro/pull/13612).

## Symptom

On a booking page, and on a form's booking step, pressing Enter in the details or the confirm button dropped keyboard focus to the page, whether the booking was made, refused or left unanswered. On the receipt, Cancel, Keep booking, a new time and Keep current time did the same. A keyboard or screen reader visitor started over from the top. A keyboard-focused time also looked the same as the times around it.

## Root cause

Sending disables the fields and the button while the booking is in flight, and the receipt's actions remove the buttons that started them. A disabled or removed control can't hold focus, so the browser moves it to the body, and nothing moved it anywhere afterwards. The times are `@ui` secondary Buttons, whose only keyboard focus style darkens their muted text, about one shade in light mode.

## Fix

The receipt's heading takes focus when it appears and the keyboard has lost its place. A refused booking returns focus to the control that sent it, under the alert. A lost answer holds focus on the finishing status, then on Try again. One check, `keyboardAdrift`, decides whether the keyboard has lost its place: it is on the page, the finishing status or a control that sending disabled, and in an embedded frame only while the frame has focus. So a late answer never takes the keyboard back. On the receipt, the heading, which says what happened, takes focus after a cancel or a new time; Keep booking returns focus to Cancel booking and Keep current time to Reschedule; a refused cancel or new time returns it to the button that sent it. The times take the 2 px accent ring the days use.

## How it was found

A keyboard walk of the booking page on dev while checking the month's Tab stop and the time → details → back focus path.

## Prevention

`booking.browser.e2e.ts` covers the keyboard after a made, tapped, refused, lost and late-answered booking, through Cancel, Keep booking, a lost cancel, Keep current time and a new time on the receipt, and compares a focused time's ring with a focused day's. The form's `preview.browser.e2e.ts` covers a refused booking on a live form's booking step. All of these fail without the fix.

## Prior art

- [#13539](https://github.com/macro-inc/macro/pull/13539): swapping the times for the details unmounted the focused time; the fix gave focus an explicit target (the details heading), the pattern reused here for the receipt and the finishing status.
- [#13392](https://github.com/macro-inc/macro/pull/13392): retrying a day's times returns focus to Refresh, the precedent for returning focus to the control the visitor used.
- [#13139](https://github.com/macro-inc/macro/pull/13139): restoring focus only when the user has not moved elsewhere, which `keyboardAdrift` follows so a late answer steals nothing.
