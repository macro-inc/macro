---
pr: 1824
title: "fix(soup): Missing preview button and hotkey"
date: 2026-03-06
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): Missing preview button and hotkey

[#1824](https://github.com/macro-inc/macro/pull/1824), merged 2026-03-06.

## Symptom

The list view had no preview button or Space shortcut.

## Root cause

In `soup-view.tsx`, the split header did not expose a preview action, and the view did not register the corresponding hotkey.

## Fix

Add a Preview button to `SplitHeaderRight` and register the Space hotkey. Route both through the same preview toggle.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
