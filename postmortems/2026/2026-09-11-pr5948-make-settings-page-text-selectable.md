---
pr: 5948
title: "fix(settings): make settings page text selectable"
date: 2026-09-11
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/primitives.tsx"
severity: user-facing
source: enriched
---

# fix(settings): make settings page text selectable

[#5948](https://github.com/macro-inc/macro/pull/5948), merged 2026-09-11.

## Symptom

Text on the Settings page could not be selected.

## Root cause

The shared `SettingsPage` wrapper did not opt its children into text selection.

## Fix

Add `select-children` to that wrapper in `settings/primitives.tsx`. Text within the scrollable page becomes selectable.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
