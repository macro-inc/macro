---
pr: 488
title: "fix: Auto focus first item in recipient selector when typing and mount"
date: 2025-12-08
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix: Auto focus first item in recipient selector when typing and mount

[#488](https://github.com/macro-inc/macro/pull/488), merged 2025-12-08.

## Symptom

The recipient selector did not automatically focus the first option when the list mounted or when a user typed.

## Root cause

`RecipientSelector.tsx` mounted the listbox without a first-item autofocus setting. Its input callback only called `setInputValue`, leaving the listbox's keyboard focus state untouched.

## Fix

`RecipientSelector` sets `autoFocus="first"` on the listbox. After updating the input, it dispatches a bubbling `ArrowDown` event to the listbox in a microtask so the combobox updates its focus state. It also enables focus wrapping.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
