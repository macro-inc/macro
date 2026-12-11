---
pr: 925
title: "fix(crm): keep keyboard focus in Add deal after choosing a company"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/record-search.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.test.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): keep keyboard focus in Add deal after choosing a company

[#925](https://github.com/macro-inc/macro-internal/pull/925).

## Symptom

In a pipeline's **Add deal** or **Add contact** dialog, choosing a company or person from the search left keyboard focus on the page behind the modal: no control showed focus until Tab brought it back. **Change company**, **Choose an existing company**, **Use suggested company**, and a submit that first creates the typed record did the same.

## Root cause

The record picker swaps one control for another as the choice changes (search, chosen record, new-record fields), and the control that had focus is the one it unmounts. Only the new-record fields focused themselves on mount; nothing handed focus on for the other swaps.

## Fix

`add-pipeline-record.tsx` moves focus in a microtask, only while focus is still outside the dialog and never on a touch device: a choice moves on to the first pipeline field through GridCell's `onReady` control, falling back to **Change company** or the company chooser; going back focuses the search; a refused submit focuses **Add deal**. The first field is preferred over **Change company** so that a second Enter cannot drop the pick.

## How it was found

The dev walk of #918: after Enter picked a company in Add deal, `document.activeElement` was `<body>`.

## Prevention

`add-pipeline-record.test.tsx` checks focus after a pick by Enter, a return to the search, a suggested company, a refused submit, a checkbox as the first field, and that a phone keeps focus where it was; each fails without the fix.

## Prior art

- #12743 (merge dialog steps): each step names its focus target and never focuses the irreversible action; followed here for the next field and the retry.
- #609 (contact's company picker): after a save, focus the value that replaced the picker, skipping touch.
- #581 (phone numbers): a removed control hands focus to its replacement; check sibling controls for the same gap, which is why the suggestion and submit swaps are included.
- #606 (record details): move focus only when it has fallen to the page, never from where the person moved it.
