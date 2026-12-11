---
pr: 910
title: "fix(menu): close a menu with Escape on an unavailable choice"
date: 2026-12-11
area: "menu"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/tests/functional/crm-record-privacy.spec.ts"
severity: user-facing
source: written
---

# fix(menu): close a menu with Escape on an unavailable choice

[#910](https://github.com/macro-inc/macro-internal/pull/910).

## Symptom

With the keyboard on a menu row that can't be chosen and says why (a `disabledReason` row, such as Just me in a CRM record's Who can see this), Escape did nothing: the menu stayed open however many times it was pressed. From any other row one Escape closed it.

## Root cause

`UnavailableItem` shows the reason in a `Tooltip` held open while the row has focus, and Kobalte stacks that tooltip as a dismissable layer above the menu. Escape first reaches the menu's list handler, which marks it handled (`preventDefault`); only then do the layers' document listeners run, and only the top one acts. The tooltip was on top, and since #13696 it hides itself on Escape only when nothing has marked the key handled, so it stayed, and the menu underneath never got the key.

## Fix

The unavailable row hides its reason as Escape reaches it, before the menu's handlers run. The tooltip leaves the layer stack at once, so the menu is on top and closes on the first Escape, returning focus to its trigger like any other row.

## How it was found

A keyboard dev walk of the private CRM records control.

## Prevention

`tests/functional/crm-record-privacy.spec.ts` highlights a refused Just me from the keyboard, sees its reason, presses Escape once and expects the menu and the reason gone and focus back on the control; it fails without the change.

## Prior art

- #13696: Escape hides a tooltip its owner holds open, so the next Escape reaches the parent. Its `defaultPrevented` guard is what a menu's list handler defeats here; the guard stays, and the row hides its own tooltip first.
- #11646: the same `disabledReason` tooltip took the Escape meant for the Members menu, worked around in that one menu.
- #6927: a nested Kobalte layer (a hover card) took events meant for its parent; fixed in the shared component, as this is.
