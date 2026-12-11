---
pr: 927
title: "fix(crm): let the keyboard reach and open a new contact's company chooser"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/company-select.test.tsx"
  - "apps/web/src/features/crm/components/company-select.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): let the keyboard reach and open a new contact's company chooser

[#927](https://github.com/macro-inc/macro-internal/pull/927).

## Symptom

In **New contact** and a contact pipeline's **Add contact**, Tab skipped the company chooser, and pressing Enter on it did nothing, so a keyboard user could not give a new contact a company.

## Root cause

`CompanySelect` renders a Kobalte Combobox whose search sits inside the menu. Kobalte's `Combobox.Trigger` defaults to `tabIndex=-1` and opens only on a pointer press, because it expects the input next to it to take keyboard focus. With the input moved into the menu, nothing reachable from the keyboard opened it.

## Fix

The trigger gets `tabIndex={0}`. Enter, Space, ArrowDown and ArrowUp without Cmd, Ctrl or Alt open the menu through Kobalte's own combobox state, captured with `useComboboxContext()`, and then focus the search. Kobalte still highlights the chosen company, closes the menu, clears the search and returns focus to the trigger. Modified keys pass through, so Cmd/Ctrl+Enter still submits New contact.

## How it was found

The dev walk of #918 tabbed through Add contact and never reached the chooser.

## Prevention

`company-select.test.tsx` checks that Tab reaches the trigger, that Enter, Space, ArrowDown and ArrowUp open it with the search focused, that a keyboard pick calls `onChange` once, and that Control+Enter reaches the form with the menu closed. Each check fails without the fix.

## Prior art

- #13126 (Search filter chips): the same Kobalte trigger default left a combobox unreachable from the keyboard. It was fixed the same way, by putting the trigger in the tab order and opening it from a keydown.
- #14802 (phone country picker): the template for a trigger whose search lives in the menu.
- #638 (mention menu): a key handler on a picker must not swallow keys the surrounding form owns. The independent review caught the Cmd/Ctrl+Enter case here.
- #609 (contact's company picker): focus returns to the control that opened the picker.
