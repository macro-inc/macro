---
pr: 13713
title: "fix(scheduling): step the booking link duration boxes with the arrow keys"
date: 2026-12-04
area: "scheduling"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/NumberUnitInput.tsx"
  - "apps/web/src/features/scheduling/browser-test/booking-link-editor.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/booking-duration-input.tsx"
  - "apps/web/src/features/scheduling/components/event-editor.tsx"
  - "apps/web/src/features/scheduling/core/types.ts"
  - "postmortems/2026/2026-12-04-pr13713-step-the-booking-link-duration-boxes-with-the-arrow-keys.md"
severity: user-facing
source: written
---

# fix(scheduling): step the booking link duration boxes with the arrow keys

[#13713](https://github.com/macro-inc/macro/pull/13713), merged YYYY-MM-DD.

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

The boxes handle the keys themselves and step the whole duration rather
than each box alone. Letting Kobalte's keys through was tried first: given
the bounds a duration needs (0 to 8 hours, 0 to 59 minutes), it clamps a step
past the top to the last whole step below it, so Page Up on the hours box
went to 0 and on 51 minutes to 50, and minutes could never carry into hours.
Now the arrows move a minute or an hour, Page Up and Page
Down ten of them, Home and End the box's bounds, minutes carry into and
borrow from the hours, an emptied box counts as 0, and nothing steps outside
the duration's limits (5 minutes to 8 hours), which the validation, the
slider and the boxes now share. Enter still keeps the editor on Details.

## How it was found

Walking the duration box fix (#13620) on dev with the keyboard.

## Prevention

`booking-link-editor.browser.e2e.ts` presses every key in both boxes,
including the carry, both limits, an emptied box and typed values past the
longest, checks Enter
still leaves the editor on Details, and checks the slider follows the total;
it fails on the old box at the first ArrowUp. `NumberUnitInput`'s doc block
says an input's own `onKeyDown` must handle the stepping keys.

## Prior art

None found: no earlier fix covers a number field or spin button that ignored
arrow keys. The booking sliders beside the boxes move ten steps with Page Up
and Page Down, the precedent the boxes now share.
