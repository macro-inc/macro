---
pr: 6107
title: "fix(calendar): use Checkbox.Label instead of a label root"
date: 2026-09-01
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.test.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "apps/web/src/features/theme/components/ThemeTokenEditor.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): use Checkbox.Label instead of a label root

[#6107](https://github.com/macro-inc/macro/pull/6107), merged 2026-09-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Rendering the `Checkbox` root as a `<label>` made `Checkbox.Control` toggle twice — Kobalte's control toggles on click, then the label forwards the same click to the hidden input and toggles it back — so the calendars list only responded to clicks outside the checkbox. Wrapping the row content in `Checkbox.Label` instead keeps the whole row clickable and leaves the control with a single toggle. Same fix applied to the mobile calendar drawer and the theme token editor, which had the same shape.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/SourceControls.test.tsx`

## Prior art

_not recorded_
