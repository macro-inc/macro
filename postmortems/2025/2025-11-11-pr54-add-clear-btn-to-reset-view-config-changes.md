---
pr: 54
title: "fix(unified-list): add clear btn to reset view config changes"
date: 2025-11-11
area: "unified-list"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
severity: user-facing
source: enriched
---

# fix(unified-list): add clear btn to reset view config changes

[#54](https://github.com/macro-inc/macro/pull/54), merged 2025-11-11.

## Symptom

The unified list had no control to discard unsaved view configuration changes.

## Root cause

The configuration controls in `UnifiedListView.tsx` compared against `initialConfig` but only exposed a save action.

## Fix

Add a reset handler that restores the saved filters, sort and display settings in one batch. Also synchronize the selected sort when loading a view and update the baseline after saving a default view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
