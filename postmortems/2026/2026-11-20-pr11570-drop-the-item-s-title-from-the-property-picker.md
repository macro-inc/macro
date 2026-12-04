---
pr: 11570
title: "fix(property): drop the item's title from the property picker and toast"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx"
  - "apps/web/src/features/block-md/component/TaskComposerPropertyEditor.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/task-composer/views/shared/task-composer-parts.tsx"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
severity: user-facing
source: backfilled
---

# fix(property): drop the item's title from the property picker and toast

[#11570](https://github.com/macro-inc/macro/pull/11570), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Setting a property through the property editor showed the item's whole title above the options and confirmed the save with "Set Companies for <whole title>". On a long title the picker opened with a wide grey bar (running past the edge of the phone drawer) and the toast wrapped to four or five lines, both repeating a title the person was already looking at.

## Fix

- `PropertyEditorDialog` no longer has a title row: no item chip (or two chips and "+N more" for a selection), and no task title in the composer.
- The toast after a save from `PropertyEditorModal` names only the property: "Companies set", or "Companies set on 3 items" when several items changed. It is a plural message, `entityActions.toastPropertySet`, translated into the 20 interface languages.
- Removed what only the title row used: `EditingEntityPreview`, `propertyEditorEntityName`, and the `name` props of `PropertyEditorDialog` and `TaskComposerPropertyEditor`.
- Docs: a "Property editor" section in the property README.
- No new test: CODING.md asks for none on copy or on showing and hiding an element. The i18n tests check the new message's plural forms and placeholders in every language.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/InlineTaskProperties.test.tsx`

## Prior art

_not recorded_
