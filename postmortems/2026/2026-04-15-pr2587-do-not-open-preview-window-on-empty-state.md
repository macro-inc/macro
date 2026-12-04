---
pr: 2587
title: "fix(preview): do not open preview window on empty state"
date: 2026-04-15
area: "preview"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(preview): do not open preview window on empty state

[#2587](https://github.com/macro-inc/macro/pull/2587), merged 2026-04-15.

## Symptom

The Soup preview pane could open when the list had no focused item.

## Root cause

In `soup-view.tsx`, the preview pane layout and rendering were gated by preview state without requiring an entity to preview.

## Fix

The preview now checks `soup.focus.item()` when setting the split layout and deciding whether to render the pane. An empty view has no active preview.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
