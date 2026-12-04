---
pr: 0
title: "fix(scheduling): step the booking link duration boxes with the arrow keys"
date: 2026-12-04
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/NumberUnitInput.tsx"
  - "apps/web/src/features/scheduling/browser-test/booking-link-editor.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/booking-duration-input.tsx"
  - "apps/web/src/features/scheduling/components/event-editor.tsx"
  - "postmortems/2026/2026-12-04-pr0-step-the-booking-link-duration-boxes-with-the-arrow-keys.md"
severity: user-facing
source: written
---

# fix(scheduling): step the booking link duration boxes with the arrow keys

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

In the booking link editor, the Duration hours and minutes boxes ignored the
Up and Down arrow keys; only the slider beside them stepped. The boxes are
announced as spin buttons, which step on arrows, and the Booking rules
boxes in the same editor did.

## Root cause

Kobalte's NumberField input steps its value in a key handler on the spin
button it renders, then spreads the caller's remaining props onto the same
input after it. The duration boxes passed their own `onKeyDown`, to keep
Enter from submitting the editor's form, so that handler replaced Kobalte's
and no key stepped the value. It has been this way since the boxes were
added in #8005.

## Fix

The Enter handler moved to the group around both boxes, where the keydown
still arrives before the form submits, so each input keeps Kobalte's handler:
the arrows step by one, Page Up and Page Down by ten, and Home and End go to
the box's bounds. The boxes now have bounds for End to reach: the hours box
the longest duration (8 hours), the minutes box 59.

## How it was found

Walking the duration box fix (#13620) on dev with the keyboard.

## Prevention

`booking-link-editor.browser.e2e.ts` steps both boxes with every key Kobalte
handles, checks Enter still leaves the editor on Details, and checks the
slider follows the total; it fails on the old box at the first ArrowUp.
`NumberUnitInput`'s doc block says not to give its input an `onKeyDown`.

## Prior art

None found: no earlier fix covers a number field or spin button that ignored
arrow keys. The booking sliders beside the boxes step by ten with Page Up and
Page Down, the precedent the boxes now share.
