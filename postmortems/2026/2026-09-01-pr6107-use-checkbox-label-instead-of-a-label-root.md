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
source: enriched
---

# fix(calendar): use Checkbox.Label instead of a label root

[#6107](https://github.com/macro-inc/macro/pull/6107), merged 2026-09-01.

## Symptom

Clicking a calendar checkbox itself did not toggle its visible state.

## Root cause

A label root forwarded the control's click to the hidden input after the control had already toggled, reversing the first toggle.

## Fix

Use `Checkbox.Label` around row content with a regular checkbox root in `CalendarSettingsDropdown.tsx` and the theme token editor. Row clicks still work and the control toggles once.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
