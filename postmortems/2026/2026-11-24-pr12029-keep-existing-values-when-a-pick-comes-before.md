---
pr: 12029
title: "fix(properties): keep existing values when a pick comes before they load"
date: 2026-11-24
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/CommandMenuPrimitives.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.test.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editor/link-property-editor.tsx"
  - "apps/web/src/features/property/editor/saved-value-guard.test.tsx"
  - "apps/web/src/features/property/editor/saved-value-status.tsx"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(properties): keep existing values when a pick comes before they load

[#12029](https://github.com/macro-inc/macro/pull/12029), merged 2026-11-24.

## Symptom

Picking a value before a multi-value property finished loading could silently overwrite its existing values.

## Root cause

The select and entity editors accepted changes before the item's saved selection was available, so the write started from an empty set.

## Fix

The editors wait for saved values before showing options or accepting Enter, while preserving the typed search. Rows arriving after the wait start without an active highlight so Enter does not accidentally choose Clear all.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/editor/saved-value-guard.test.tsx` covers delayed and failed value reads, and `entity-property-editor.test.tsx` updates editor coverage.

## Prior art

- [#11926](https://github.com/macro-inc/macro/pull/11926): Addressed saved-value handling for the Link property editor.
