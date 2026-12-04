---
pr: 3780
title: "fix(email): stop backspace from deselecting an inbox in the selector"
date: 2026-06-04
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
severity: user-facing
source: backfilled
---

# fix(email): stop backspace from deselecting an inbox in the selector

[#3780](https://github.com/macro-inc/macro/pull/3780), merged 2026-06-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the mail inbox selector, pressing Backspace with the search box empty no longer unchecks the last inbox — kobalte combobox's `removeOnBackspace` is now disabled for that menu (other filter menus are unchanged).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
