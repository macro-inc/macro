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
source: backfilled
---

# fix(properties): keep existing values when a pick comes before they load

[#12029](https://github.com/macro-inc/macro/pull/12029), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

The property editor that list rows, the command menu and shortcuts open can appear before the item's own values are read. Picking a value in that moment saved only the pick: on a property that holds several values (assignees, companies, related docs, a custom multi-select) the values already there were lost without any sign.

Screenshots use a throwaway multi-select property. Before: the options are pickable, and nothing shows as selected, although two are.

| Before | After |
| --- | --- |
|  |  |

After the values arrive, when reading fails, and on phone:

## Fix

- The select and entity editors now wait for the item's saved values, as the Link editor already did. Until they are read the editor says "Loading …" (or "Couldn't load this item's …" when the read fails), lists no rows, and Enter does nothing. Typed search text is kept.
- A property that holds one value is still editable straight away: it is replaced either way.
- The tag editor waits only while the tags load. Tags were not being lost, because their saves are additions and removals the server merges, but while unread every tag looked unapplied, so an applied one could not be removed. A failed read still allows tagging.
- Rows that arrive after a wait start with none highlighted. Their first row is **Clear all**, so an Enter pressed while waiting, or again as they appeared, would have cleared values the person had not seen.
- A property read from an item carries no options unless it is built in, so a custom select property's list emptied as soon as its value loaded. The editor now takes missing options from the property's definition. Without this, waiting for the value would have left nothing to pick.
- The Link editor's loading and failed messages are now the shared `SavedValueStatus`, and all three go through the translations.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editor/entity-property-editor.test.tsx`
- `apps/web/src/features/property/editor/saved-value-guard.test.tsx`

## Prior art

_not recorded_
