---
pr: 13620
title: "fix(scheduling): fit three digits in the booking link duration boxes"
date: 2026-12-04
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/scheduling/browser-test/booking-link-editor.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/components/booking-duration-input.tsx"
  - "postmortems/2026/2026-12-04-pr13620-fit-three-digits-in-the-booking-link-duration-boxes.md"
severity: user-facing
source: written
---

# fix(scheduling): fit three digits in the booking link duration boxes

[#13620](https://github.com/macro-inc/macro/pull/13620), merged 2026-12-04.

## Symptom

On desktop, the booking link editor's Duration minutes box cut off its value:
a 30 minute link showed "3(" in the new and edit dialogs. On phones a saved
value showed whole, but a typed three-digit value such as 480 lost its edge.

## Root cause

The box sized itself as `Nch + 0.75rem`, assuming its own `px-1.5` padding on
both sides. On non-touch devices `InputGroup.Input` adds `first:ps-3`, and
`cn` keeps that variant beside `px-1.5`, so the box got 12px of start padding
and room for one digit. Touch devices skip that rule, but there the box was
still sized by `ch`, the width of a zero, and some of Inter's digits are wider.

## Fix

Size the text area instead of the whole box (`box-content`), so the box's
padding no longer eats into it: at least three digits wide, growing past
that. Digits use tabular figures, right-aligned beside their unit, and each
gets `1ch + 0.1em`, because Inter's tabular digits are wider than its zero.

## How it was found

Seen while verifying a calendar change on dev at desktop width.

## Prevention

`booking-link-editor.browser.e2e.ts` checks that both boxes, in the new and
edit dialogs on desktop and phone, show their value and three typed digits in
each of the app's fonts (Inter, Playfair Display, Roboto Mono) and the system
sans-serif, with each web font confirmed loaded. On the old sizing every test
fails: desktop with the minutes box's "30", phone with a typed "480".

## Prior art

None found. The box came from #8005 and was last changed in #8859; neither
was a fix.
