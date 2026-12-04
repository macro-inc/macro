---
pr: 12047
title: "fix(properties): keep Enter from clearing values as a picker opens"
date: 2026-11-24
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editor/guarded-highlight.ts"
  - "apps/web/src/features/property/editor/link-property-editor.tsx"
  - "apps/web/src/features/property/editor/saved-value-guard.test.tsx"
  - "apps/web/src/features/property/editor/saved-value-status.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(properties): keep Enter from clearing values as a picker opens

[#12047](https://github.com/macro-inc/macro/pull/12047), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

The property editor lists **Clear all** first when nothing is typed and the items hold values, and it opened with that row highlighted. Enter right after opening, for example the `t` shortcut followed by Enter, cleared every value. With several list rows selected, it cleared the tags on all of them, with no undo.

| Before: Clear all is highlighted on open | After: nothing is highlighted until a row is chosen |
| --- | --- |
|  |  |

## Fix

The Link editor in the same dialog already avoided this. With nothing typed, it highlights no row until the arrow keys or the pointer move to one, so Enter on an empty field deletes nothing. The select, entity and tag editors now follow the same rule whenever their first row is **Clear all**, and all four share it (`editor/guarded-highlight.ts`):

- Enter right after opening does nothing.
- ArrowDown highlights the first row (Clear all), so clearing on purpose takes one more key. ArrowUp goes to the last row, and hovering highlights as before.
- Typing starts over: the first match is highlighted, so typing a value and pressing Enter still adds it.
- On touch, rows are tapped as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editor/saved-value-guard.test.tsx`

## Prior art

_not recorded_
