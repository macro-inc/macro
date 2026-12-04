---
pr: 4384
title: "fix(ui): fix vertical thrash in current sidebar"
date: 2026-06-29
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/app-sidebar/sidebar.tsx"
  - "js/app/packages/ui/components/Button.tsx"
  - "js/app/packages/ui/components/NavRow.tsx"
  - "js/app/packages/ui/components/Tooltip.tsx"
severity: user-facing
source: enriched
---

# fix(ui): fix vertical thrash in current sidebar

[#4384](https://github.com/macro-inc/macro/pull/4384), merged 2026-06-29.

## Symptom

The sidebar jumped vertically as its controls changed.

## Root cause

_not recorded_

## Fix

Give the sidebar shortcuts and action buttons a consistent height and full-width layout. In `Button.tsx` and `Tooltip.tsx`, support full-width wrappers and controlling tooltip activation without changing the button layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
