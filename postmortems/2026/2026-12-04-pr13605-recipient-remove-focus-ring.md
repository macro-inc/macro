---
pr: 13605
title: "fix(email): show a focus ring on a recipient's remove button"
date: 2026-12-04
area: "email"
crates:
  - "apps/web"
paths:
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/features/email-compose/browser-test/recipient-remove.app.e2e.ts"
severity: user-facing
source: written
---

# fix(email): show a focus ring on a recipient's remove button

[#13605](https://github.com/macro-inc/macro/pull/13605), merged 2026-12-04.

## Symptom

With the keyboard on a recipient chip's "Remove <name>" button, the only sign
was a red X on a faint background, the same as hovering it, so it was hard to
tell which recipient Enter would remove.

## Root cause

#13577 made the X a button and gave it a keyboard focus state that mirrors its
hover colours, copying `ChipCombobox`'s chip, which has no focus state at all.
The app's base layer removes `:focus-visible` outlines, so a button without a
ring class shows nothing else.

## Fix

The button also draws `ring-2 ring-edge-focus` under `keyboard:focus-visible`,
the ring the app's small icon buttons use, gated on keyboard modality so taps
and clicks never show it. Hover is unchanged; the chip's padding leaves room
for the ring inside its `overflow-hidden`.

## How it was found

The dev walk of #13577's keyboard removal: the focused button's screenshot
showed no visible focus beyond the hover colours.

## Prevention

`recipient-remove.app.e2e.ts` presses the button by keyboard and asserts its
computed `box-shadow` carries the 2px ring once it is focused, and none before.
`ChipCombobox`'s remove button still has no focus state.

## Prior art

- [#13577](https://github.com/macro-inc/macro/pull/13577): made the X a labelled button; its focus state only mirrored hover.
- [#9251](https://github.com/macro-inc/macro/pull/9251): focus rings must stay off touch, hence the `keyboard:` gate.
