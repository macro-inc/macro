---
pr: 6048
title: "fix(calendar): open event guest list on the first click"
date: 2026-08-31
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventPropertyPills.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/editors/selectors/types.ts"
severity: user-facing
source: enriched
---

# fix(calendar): open event guest list on the first click

[#6048](https://github.com/macro-inc/macro/pull/6048), merged 2026-08-31.

## Symptom

The calendar composer could require two clicks to open the guest picker. Portal workarounds could also clip the list or leave its search unfocusable.

## Root cause

In `EventPropertyPills.tsx`, the portaled combobox search received focus outside the composer dialog. The dialog recaptured focus and the combobox treated the move as dismissal.

## Fix

The guest pill now uses the shared property dropdown and entity selector inside a viewport-fitting popover. The selector supports adding custom email recipients through `allowCustomEmail`.

## How it was found

_not recorded_

## Prevention

`calendar/components/composer/EventPropertyPills.test.tsx` checks that one click opens the guest list from the title field in an open dialog.

## Prior art

- [#5893](https://github.com/macro-inc/macro/pull/5893): Fixed keyboard selection in the calendar guest picker.
