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
source: enriched
---

# fix(property): drop the item's title from the property picker and toast

[#11570](https://github.com/macro-inc/macro/pull/11570), merged 2026-11-20.

## Symptom

Long item names could overflow a phone property picker and make its save toast wrap across several lines.

## Root cause

`PropertyEditorDialog` repeated the item title in the picker, and `PropertyEditorModal` included it in the success message.

## Fix

The dialog removes its item preview row. The modal uses `entityActions.toastPropertySet` to report the property name and, for bulk edits, the item count.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
