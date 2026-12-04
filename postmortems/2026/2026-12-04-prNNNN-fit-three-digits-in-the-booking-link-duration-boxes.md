---
pr: NNNN
title: "fix(scheduling): fit three digits in the booking link duration boxes"
date: 2026-12-04
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/scheduling/browser-test/booking-link-editor.browser.e2e.ts"
  - "apps/web/src/features/scheduling/components/booking-duration-input.tsx"
  - "postmortems/2026/2026-12-04-prNNNN-fit-three-digits-in-the-booking-link-duration-boxes.md"
severity: user-facing
source: written
---

# fix(scheduling): fit three digits in the booking link duration boxes

[#NNNN](https://github.com/macro-inc/macro/pull/NNNN), merged 2026-12-04.

## Symptom

On desktop, the booking link editor's Duration minutes box cut off its value:
a 30 minute link showed "3(" in the new and edit dialogs. The phone sheet
showed the whole value.

## Root cause

The box sized itself as `Nch + 0.75rem`, assuming its own `px-1.5` padding on
both sides. On non-touch devices `InputGroup.Input` adds `first:ps-3`, and
`cn` keeps that variant beside `px-1.5`, so the box got 12px of start padding
and room for one digit. Touch devices skip that rule, so phones were fine.

## Fix

Size the text area instead of the whole box (`box-content`), so the box's
padding no longer eats into it: at least three digits wide, growing past
that, with 1px for digits a hair wider than a zero. Digits use tabular
figures and sit right-aligned beside their unit.

## How it was found

Seen while verifying a calendar change on dev at desktop width.

## Prevention

`booking-link-editor.browser.e2e.ts` checks that both boxes, in the new and
edit dialogs on desktop and phone, show their value and three typed digits in
the sans, serif and mono font stacks. Its desktop cases fail on the old
sizing with the minutes box's "30".

## Prior art

None found. The box came from #8005 and was last changed in #8859; neither
was a fix.
