---
pr: 1424
title: "fix(crm): close only the open list on a tap above New contact's sheet"
date: 2026-12-14
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/components/ui/components/Dialog.tsx"
  - "apps/web/src/features/crm/components/company-select.tsx"
  - "apps/web/src/features/crm/views/create-contact.tsx"
  - "apps/web/src/features/crm/views/create-visibility-menu.tsx"
  - "apps/web/tests/ui/database/company-select.browser.e2e.ts"
  - "apps/web/tests/ui/database/company-select.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-14-pr1425-return-tab-from-the-company-search-to-the-company-field-on-a-phone.md"
  - "postmortems/2026/2026-12-14-pr1424-close-only-the-open-list-on-a-tap-above-new-contact-s-sheet.md"
severity: user-facing
source: written
---

# fix(crm): close only the open list on a tap above New contact's sheet

[#1424](https://github.com/macro-inc/macro-internal/pull/1424).

## Symptom

On a phone, with New contact's company list or visibility menu open, one tap on the scrim above the sheet closed the whole sheet. On desktop, a click outside the dialog closes only the open list or menu.

## Root cause

On a phone, `Dialog` is a Corvu drawer. Corvu decides an outside press at its pointerup and knows nothing of Kobalte's layers. On touch, Kobalte closes a popup at the tap's click, after that pointerup, so the sheet closed first. The guard in `MobileDrawer` from macro-inc/macro#6975 covers only a modal menu over a sheet whose scrim lets pointer events through to `<html>`. `Dialog`'s sheet keeps its scrim pressable, so the tap landed on the scrim.

## Fix

- New contact tracks whether its company list or its visibility menu is open. Each now reports that through `onOpenChange`, and reports closed if it is removed while open. While one is open, the `onOutsidePointer` New contact passes to `Dialog` refuses the sheet's dismissal, and Kobalte closes the popup at the tap's click.
- `Dialog` hands that prop to the phone sheet only. Desktop dialogs and every dialog that doesn't pass it are unchanged.
- A dialog that passes it also gets a click listener on its scrim, because Safari on iOS sends a tap's click only to an element that listens for one, and that click is what closes the popup. The listener's tap highlight is made transparent so the screen doesn't flash.
- A mouse on a touch phone closes the popup as it presses, so the sheet then sees it closed and closes with it, as before. The same refusal for every touch dialog is left to a separate change.

## How it was found

An earlier phone dev check of New contact's company picker.

## Prevention

The database browser harness renders the company field and the visibility menu inside the production `Dialog`, wired as New contact wires them. On the phone, the spec taps above the sheet with the list open (with rows and with no match) and with the menu open. The first tap must close only the popup, and the second must close the sheet. A pick in the menu, which sits outside the sheet, must keep the sheet open. It also checks over CDP that the scrim has its own click listener. With main's `Dialog`, the tap and listener checks fail; the pick keeps the sheet open either way.

## Prior art

- [macro-inc/macro#6975](https://github.com/macro-inc/macro/pull/6975): a menu over a sheet made the tap look outside the drawer, and the sheet left that press to the menu. This applies the same rule to New contact's sheet, whose scrim stays pressable.
- [macro-inc/macro#14948](https://github.com/macro-inc/macro/pull/14948): a nested `PickerSheet` backdrop tap closed its parent `Dialog`. A nested layer must count as part of the surface the parent checks.
- [macro-inc/macro#8709](https://github.com/macro-inc/macro/pull/8709) and [macro-inc/macro#8839](https://github.com/macro-inc/macro/pull/8839): the rest of a dismissing tap is swallowed only when the sheet really closed. A refused dismissal leaves the tap's click to the popup, and this fix relies on that click.
- [macro-inc/macro#3634](https://github.com/macro-inc/macro/pull/3634): an earlier fix to menu dismissal inside the share drawer.
