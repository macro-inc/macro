---
pr: 13637
title: "fix(email): show a focus ring on a filter chip's remove button"
date: 2026-12-04
area: "email"
crates:
  - "apps/web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/ChipCombobox.tsx"
  - "apps/web/src/features/email-view/browser-test/chip-field.browser.e2e.ts"
  - "apps/web/src/features/email-view/browser-test/chip-field.html"
  - "apps/web/src/features/email-view/browser-test/chip-field.tsx"
severity: user-facing
source: written
---

# fix(email): show a focus ring on a filter chip's remove button

[#13637](https://github.com/macro-inc/macro/pull/13637), merged 2026-12-04.

## Symptom

In Mail's filter and saved-view fields, tabbing onto a chip's remove button
showed nothing, so a keyboard user could not tell which chip Enter would remove.

## Root cause

`ChipCombobox`'s remove button styled only hover. The app's base layer removes
`:focus-visible` outlines, so a raw button without a focus class shows no
keyboard focus at all.

## Fix

The button takes the recipient chip's keyboard-only focus state: the hover
colours plus `ring-2 ring-edge-focus` under `keyboard:focus-visible`, so taps
and clicks never show it. The ring fills the chip's 2px padding exactly.

## How it was found

While fixing the same gap on the composer's recipient chips (#13605), whose
postmortem noted that `ChipCombobox` had it too.

## Prevention

`chip-field.browser.e2e.ts` tabs onto a filter chip's remove button and
asserts its computed `box-shadow` carries the 2px ring, and none before focus.

## Prior art

- [#13605](https://github.com/macro-inc/macro/pull/13605) `postmortems/2026/2026-12-04-pr13605-recipient-remove-focus-ring.md`: the same ring on the composer's recipient chips.
- [#13577](https://github.com/macro-inc/macro/pull/13577): made the recipient X a labelled button, copying this chip's button and its missing focus state.
