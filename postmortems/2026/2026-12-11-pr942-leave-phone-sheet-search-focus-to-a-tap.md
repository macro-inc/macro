---
pr: 942
title: "fix(mobile): leave phone sheet search focus to a tap"
date: 2026-12-11
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/AGENTS.md"
  - "apps/web/src/components/app/mobile/PickerSheet.tsx"
  - "apps/web/src/features/property/editors/popover/DateEditor.tsx"
  - "apps/web/src/features/property/editors/popover/StartDueEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyDateSelector.tsx"
  - "apps/web/src/features/property/editors/selectors/StartDueSelector.tsx"
  - "apps/web/src/features/templates/components/template-picker.tsx"
  - "apps/web/src/features/templates/views/mobile/template-date-editor.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(mobile): leave phone sheet search focus to a tap

[#942](https://github.com/macro-inc/macro-internal/pull/942).

## Symptom

On phones, opening the task Start or Due Date sheet or the template picker sheet put focus in its search and raised the keyboard before the user tapped it.

## Root cause

`PickerSheet.Root` always moves the keyboard into its search through `triggerFocusInput`, and the date selectors also focused their search through `useSearchInputFocus` in every host. The template picker sheet is a `Dialog`, whose phone drawer keeps focus on a leading text field.

## Fix

`PickerSheet.Root` takes `focusSearch`; the task, property and template date sheets pass `false` and hold focus on the sheet. The date selectors focus their search only in popovers, and the template picker sheet focuses itself on open.

## How it was found

Follow-up to #880: its review noted that the template date sheet forced focus on phones, and the phone sheet behavior was then decided for date and template picker sheets.

## Prevention

None automated: jsdom has no layout, so a sheet's search never counts as visible and never takes focus in tests. Focus was checked in a phone-emulated browser, and the app shell `AGENTS.md` records the convention.

## Prior art

- [#880](https://github.com/macro-inc/macro-internal/pull/880) `postmortems/2026/2026-12-11-pr880-restore-template-picking-changed-state-and-search-focus.md`: restored desktop menu search focus with `useSearchInputFocus` after the menu settles.
