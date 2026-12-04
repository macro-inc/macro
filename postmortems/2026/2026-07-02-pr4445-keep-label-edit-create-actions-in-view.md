---
pr: 4445
title: "fix(tags): keep label edit/create actions in view"
date: 2026-07-02
area: "tags"
crates: []
paths:
  - "js/app/packages/property/src/tags/TagPicker.tsx"
severity: user-facing
source: backfilled
---

# fix(tags): keep label edit/create actions in view

[#4445](https://github.com/macro-inc/macro/pull/4445), merged 2026-07-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the tag picker, expanding a row to edit (or the create-label row) clipped the Delete/Cancel/Save actions below the scroll viewport when it was the bottom row. Scroll the whole expanded block into view on mount and add scroll-pb so it lands at the true bottom, and focus the label input with preventScroll so it doesn't fight that scroll.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
