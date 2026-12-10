---
pr: 702
title: "fix(crm): keep a tapped Move choice from opening the next card's field"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/lib/core/mobile/swallowRestOfTap.ts"
  - "apps/web/tests/functional/database-board-move-tap.spec.ts"
  - "apps/web/tests/functional/database-board-move-tap/fixture.tsx"
  - "apps/web/tests/functional/database-board-move-tap/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr702-keep-a-tapped-move-choice-from-opening-the-next-card-s-field.md"
severity: user-facing
source: written
---

# fix(crm): keep a tapped Move choice from opening the next card's field

[#702](https://github.com/macro-inc/macro-internal/pull/702).

## Symptom

On a phone, picking a stage from a pipeline board card's Move menu moved the card and also opened a field on the card below it, with the on-screen keyboard: its Revenue editor took focus.

## Root cause

The Move menu's items pick on the tap's pointerup, and the menu closes right after. A browser sends a tap's mouse events and click after its pointerup; they arrived about 16 ms later, once the menu had gone. The moved card had already left its lane and the next card had slid up under the finger, so the click landed on that card's field and opened its editor. A mouse click arrives before the menu closes, and a keyboard pick has no click, so only touch and pen showed it.

## Fix

A touch or pen pick from the Move menu swallows the rest of its tap: its mouse events and click, until that click, the next pointerdown or a key press. The helper is the one the mobile drawer already used for a tap that dismisses a sheet, moved unchanged to `@core/mobile/swallowRestOfTap` so both share it. Other menus built on the shared Dropdown leak a touch pick's click the same way; that is left for its own change in the shared Dropdown.

## How it was found

Walking the board's move announcements on dev on a phone: a tapped Move choice opened the Revenue field on the card that took the moved card's place, both when the move saved and when it was refused.

## Prevention

A browser spec on a phone viewport with touch taps a Move choice exactly where the next card's notes field lands after the move, waits for the tap's click, and checks the card moved, no editor opened and nothing was written; it fails on the code before this fix with the notes editor open. A second test checks the next tap still opens the field it lands on, so the swallow ends with its own tap.

## Prior art

- macro-inc/macro#8709 (keep a sheet's dismissing tap from pressing what it covered): added `swallowRestOfTap`, which this reuses instead of copying.
- macro-inc/macro#8839 (let a tap inside a stacked sheet press its target): arm the swallow only when the layer really goes; here only when a pick happens.
- macro-inc/macro#14770 (close the narrow navigation overlay on selection): the same click-through from a layer closing on press, fixed there by acting on click.
- macro-inc/macro#14452 (open a row on the first tap after a long press): cancelling a touch's click must leave the touchend to ancestors that need it; this swallows only mouse events and the click.
