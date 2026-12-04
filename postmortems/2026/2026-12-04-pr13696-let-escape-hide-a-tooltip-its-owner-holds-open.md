---
pr: 13696
title: "fix(ui): let Escape hide a tooltip its owner holds open"
date: 2026-12-04
area: "ui"
crates:
  - "web"
paths:
  - ".agents/rules/web/ui-primitives.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/Tooltip.tsx"
  - "apps/web/src/features/scheduling/browser-test/booking-link-editor.browser.e2e.ts"
  - "postmortems/2026/2026-12-04-pr13696-let-escape-hide-a-tooltip-its-owner-holds-open.md"
severity: user-facing
source: written
---

# fix(ui): let Escape hide a tooltip its owner holds open

[#13696](https://github.com/macro-inc/macro/pull/13696), merged YYYY-MM-DD.

## Symptom

In the booking link editor, Escape did nothing while the Duration slider had
keyboard focus: the dialog neither closed nor asked to discard changes, however
often it was pressed. Next puts focus on that slider when the duration is
invalid, so an invalid duration followed by Escape left the dialog stuck. The
Booking rules step's two sliders did the same while focused or hovered.

## Root cause

Each slider shows its value in a `Tooltip` whose `open` it holds while the
thumb is focused, hovered or dragged. Kobalte's tooltip content is a
dismissable layer: as the top layer it takes every Escape and asks the tooltip
to close. `TooltipRoot` passed the owner's `open` straight through, so the
request changed nothing, the tooltip stayed the top layer, and the dialog's
own Escape handler, which acts only for the top layer, returned without
closing anything.

## Fix

`TooltipRoot` now lets Escape hide a tooltip its owner holds open until the
owner lets go of it (its `open` turns false) or Kobalte opens it again, as on
hover, and still reports the close through `onOpenChange`. The first Escape
hides the value, the way it hides any other tooltip, and the next reaches the
dialog. A slider's value then stays hidden while its thumb keeps focus, even
as the arrows step it, until focus or the pointer comes back to the thumb. It
covers every tooltip held open with `open` whose owner ignores Kobalte's close
request: besides the three sliders, a menu row's unavailable reason
(`disabledReason`, where Escape could never close the menu), a routine's name
field, a reminder indicator and a call's share-audio reason.

## How it was found

Walking the duration box fix (#13620) on dev with the keyboard.

## Prevention

`booking-link-editor.browser.e2e.ts` presses Escape on the duration slider
after Next flags an invalid duration, and on the Booking rules step's Earliest
booking time slider: the value hides, comes back when the slider is focused
again, and the next Escape asks to discard or closes the editor. Both fail on
the old `Tooltip` with the value still shown.
The UI primitives rule says a held tooltip must still hide on Escape.

## Prior art

- #11646 noted that a `disabledReason` tooltip takes the Escape meant to close
  the Members menu and avoided the tooltip there instead of fixing it.
- #6927 fixed a shared Kobalte HoverCard whose own dismissable layer took
  events meant for something else, in the shared component.
